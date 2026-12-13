//! `roles` on a tester chain: who may tell a role, what the query service
//! answers once the account has another auth service, and who is answered.
//!
//! The auth services that speak here are `auth-any` and `auth-delg`
//! themselves: on the tester chain a transaction may be sent as a system
//! service.

#![allow(non_snake_case)]

use crate::tables::{Role, RoleTable};
use crate::Wrapper;
use psibase::services::{accounts, auth_any, auth_delegate};
use psibase::*;

const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
const CAROL: AccountNumber = account!("carol");
const DAVE: AccountNumber = account!("dave");
const ERIN: AccountNumber = account!("erin");
const ANY: AccountNumber = auth_any::SERVICE;
const DELG: AccountNumber = auth_delegate::SERVICE;
const ONLY: &str = "only the account's auth service";

fn accounts_on_auth_any(chain: &Chain) {
    for name in [ALICE, BOB, CAROL, DAVE, ERIN] {
        chain.new_account(name).unwrap();
    }
}

/// The rows, as they are in the table.
fn rows(chain: &Chain) -> Vec<Role> {
    chain.open::<_, RoleTable>().get_index_pk().iter().collect()
}

fn row(user: AccountNumber, account: AccountNumber, authService: AccountNumber) -> Role {
    Role {
        user,
        account,
        authService,
    }
}

/// What the query service answers `user` (signed in), or nobody.
fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    chain.finish_block();
    let session = user
        .map(|user| chain.login(user, Wrapper::SERVICE).unwrap())
        .unwrap_or_default();
    chain
        .graphql_auth(Wrapper::SERVICE, query, &session)
        .unwrap()
}

/// The roles `user` is answered: (account, auth service), in order.
fn roles(chain: &Chain, user: AccountNumber) -> Vec<(String, String)> {
    let reply = ask(chain, Some(user), "query { roles { account authService } }");
    let mut roles: Vec<(String, String)> = reply["data"]["roles"]
        .as_array()
        .unwrap_or_else(|| panic!("{reply}"))
        .iter()
        .map(|role| {
            (
                role["account"].as_str().unwrap().to_string(),
                role["authService"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    roles.sort();
    roles
}

fn role(account: AccountNumber, auth: AccountNumber) -> (String, String) {
    (account.to_string(), auth.to_string())
}

fn members(account: &str) -> String {
    format!("query {{ members(account: \"{account}\") }}")
}

fn refused(reply: &serde_json::Value, field: &str, text: &str) {
    assert!(reply["data"][field].is_null(), "{reply}");
    assert!(
        reply["errors"][0]["message"]
            .as_str()
            .is_some_and(|message| message.contains(text)),
        "{reply}"
    );
}

#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn only_the_accounts_auth_service_says_its_roles(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    // Alice's auth service is auth-any. Another auth service, a user and
    // alice herself are refused, and nothing is answered of it.
    Wrapper::push_from(&chain, DELG)
        .tell(BOB, ALICE, true)
        .match_error(ONLY)?;
    Wrapper::push_from(&chain, DAVE)
        .tell(BOB, ALICE, true)
        .match_error(ONLY)?;
    Wrapper::push_from(&chain, ALICE)
        .tell(BOB, ALICE, true)
        .match_error(ONLY)?;
    assert_eq!(roles(&chain, BOB), vec![]);
    assert_eq!(rows(&chain), vec![]);
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ALICE, true)
        .get()?;
    assert_eq!(rows(&chain), vec![row(BOB, ALICE, ANY)]);
    assert_eq!(roles(&chain, BOB), vec![role(ALICE, ANY)]);
    // Nor does anybody else take it back.
    Wrapper::push_from(&chain, DELG)
        .tell(BOB, ALICE, false)
        .match_error(ONLY)?;
    Wrapper::push_from(&chain, BOB)
        .tell(BOB, ALICE, false)
        .match_error(ONLY)?;
    assert_eq!(roles(&chain, BOB), vec![role(ALICE, ANY)]);

    // An account is answered about itself: dave has none, and there is no
    // way to ask for bob's. Signed out, nothing is answered.
    assert_eq!(roles(&chain, DAVE), vec![]);
    refused(
        &ask(&chain, None, "query { roles { account } }"),
        "roles",
        "sign in",
    );
    // Who may act as alice is answered to those who may, and to nobody
    // else, whether or not there is anything to answer.
    let reply = ask(&chain, Some(BOB), &members("alice"));
    assert_eq!(reply["data"]["members"], serde_json::json!(["bob"]));
    let those = "only those who may act as the account";
    refused(
        &ask(&chain, Some(DAVE), &members("alice")),
        "members",
        those,
    );
    refused(&ask(&chain, Some(DAVE), &members("erin")), "members", those);
    refused(
        &ask(&chain, Some(DAVE), &members("nobody")),
        "members",
        those,
    );
    refused(&ask(&chain, None, &members("alice")), "members", "sign in");

    // Taken back: the row is gone.
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ALICE, false)
        .get()?;
    assert_eq!(roles(&chain, BOB), vec![]);
    assert_eq!(rows(&chain), vec![]);
    Ok(())
}

#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn what_a_former_auth_service_said_is_not_answered(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    for (user, account) in [(BOB, ALICE), (CAROL, ALICE), (BOB, ERIN)] {
        Wrapper::push_from(&chain, ANY)
            .tell(user, account, true)
            .get()?;
    }
    assert_eq!(roles(&chain, BOB), vec![role(ALICE, ANY), role(ERIN, ANY)]);

    // Alice selects auth-delg (owner: dave). Nothing is sent to `roles`.
    auth_delegate::Wrapper::push_from(&chain, ALICE)
        .setOwner(DAVE)
        .get()?;
    accounts::Wrapper::push_from(&chain, ALICE)
        .setAuthServ(DELG)
        .get()?;
    assert_eq!(roles(&chain, BOB), vec![role(ERIN, ANY)]);
    assert_eq!(roles(&chain, CAROL), vec![]);
    refused(
        &ask(&chain, Some(BOB), &members("alice")),
        "members",
        "only those who may act",
    );
    // The old auth service says nothing more of her; the new one does.
    Wrapper::push_from(&chain, ANY)
        .tell(CAROL, ALICE, true)
        .match_error(ONLY)?;
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ALICE, false)
        .match_error(ONLY)?;
    Wrapper::push_from(&chain, DELG)
        .tell(DAVE, ALICE, true)
        .get()?;
    assert_eq!(roles(&chain, DAVE), vec![role(ALICE, DELG)]);

    // The old rows are all still there; only the reads leave them out.
    assert_eq!(rows(&chain).len(), 4);

    // Anybody clears them, so many at a time; of the auth service that is
    // the account's now, nothing.
    Wrapper::push_from(&chain, ERIN)
        .clear(ALICE, DELG, 10)
        .match_error("still the account's auth service")?;
    Wrapper::push_from(&chain, ERIN)
        .clear(ERIN, ANY, 10)
        .match_error("still the account's auth service")?;
    assert_eq!(
        Wrapper::push_from(&chain, ERIN)
            .clear(ALICE, ANY, 1)
            .get()?,
        1
    );
    assert_eq!(rows(&chain).len(), 3);
    assert_eq!(
        Wrapper::push_from(&chain, ERIN)
            .clear(ALICE, ANY, 5)
            .get()?,
        1
    );
    assert_eq!(
        Wrapper::push_from(&chain, ERIN)
            .clear(ALICE, ANY, 5)
            .get()?,
        0
    );
    let mut left = rows(&chain);
    left.sort_by_key(|r| r.user.value);
    let mut expected = vec![row(BOB, ERIN, ANY), row(DAVE, ALICE, DELG)];
    expected.sort_by_key(|r| r.user.value);
    assert_eq!(left, expected);

    // If alice selects auth-any again, nothing it said before is answered:
    // it was cleared. (Rows NOT cleared would be answered again: a row
    // says "by this auth service", and it would be her auth service.)
    accounts::Wrapper::push_from(&chain, ALICE)
        .setAuthServ(ANY)
        .get()?;
    assert_eq!(roles(&chain, BOB), vec![role(ERIN, ANY)]);
    assert_eq!(roles(&chain, DAVE), vec![]);
    Ok(())
}
