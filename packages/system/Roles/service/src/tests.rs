//! `roles` on a tester chain: who may tell a role, what the query
//! service answers once the account has another auth service, and who
//! is answered. Each test names the fault it is there to catch.
//!
//! The auth services that speak here are `auth-any` and `auth-delg`
//! themselves: on the tester chain a transaction may be sent as a system
//! service. (`auth-multi` telling it is in that service's tests.)

#![allow(non_snake_case)]

use crate::tables::{Role, RoleTable};
use crate::{Grant, Wrapper, APPROVE, PROPOSE, VIEW};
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

fn row(user: AccountNumber, account: AccountNumber, authService: AccountNumber, level: u8) -> Role {
    Role {
        user,
        account,
        authService,
        level,
    }
}

/// What the query service answers `user` (signed in), or nobody.
fn ask(chain: &Chain, user: Option<AccountNumber>, who: AccountNumber) -> serde_json::Value {
    chain.finish_block();
    let session = user
        .map(|user| chain.login(user, Wrapper::SERVICE).unwrap())
        .unwrap_or_default();
    chain
        .graphql_auth(
            Wrapper::SERVICE,
            &format!(r#"query {{ rolesOf(who: "{who}") {{ account authService level owned }} }}"#),
            &session,
        )
        .unwrap()
}

/// The roles `user` is answered about itself: (account, auth service,
/// level), in order.
fn roles(chain: &Chain, user: AccountNumber) -> Vec<(String, String, String)> {
    let reply = ask(chain, Some(user), user);
    let mut roles: Vec<(String, String, String)> = reply["data"]["rolesOf"]
        .as_array()
        .unwrap_or_else(|| panic!("{reply}"))
        .iter()
        .map(|role| {
            (
                role["account"].as_str().unwrap().to_string(),
                role["authService"].as_str().unwrap().to_string(),
                role["level"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    roles.sort();
    roles
}

fn role(account: AccountNumber, auth: AccountNumber, level: &str) -> (String, String, String) {
    (account.to_string(), auth.to_string(), level.to_string())
}

fn refused(reply: &serde_json::Value, text: &str) {
    assert!(reply["data"]["rolesOf"].is_null(), "{reply}");
    assert!(reply["errors"].to_string().contains(text), "{reply}");
}

// FAULT: somebody other than the account's auth service (another auth
// service, a user, the account itself) gives or takes a role; or a
// person's roles are answered to somebody else.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn only_the_accounts_auth_service_says_its_roles(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    for sender in [DELG, DAVE, ALICE] {
        Wrapper::push_from(&chain, sender)
            .tell(BOB, ALICE, APPROVE)
            .match_error(ONLY)?;
        Wrapper::push_from(&chain, sender)
            .set(
                ALICE,
                vec![Grant {
                    user: BOB,
                    level: APPROVE,
                }],
            )
            .match_error(ONLY)?;
    }
    // (an account that does not exist has no auth service)
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, account!("nobody"), APPROVE)
        .match_error(ONLY)?;
    assert_eq!(roles(&chain, BOB), vec![]);
    assert_eq!(rows(&chain), vec![]);
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ALICE, 4)
        .match_error("a level is")?;

    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ALICE, PROPOSE)
        .get()?;
    assert_eq!(rows(&chain), vec![row(BOB, ALICE, ANY, PROPOSE)]);
    assert_eq!(roles(&chain, BOB), vec![role(ALICE, ANY, "propose")]);
    // Told again at another level: the one row, changed.
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ALICE, VIEW)
        .get()?;
    assert_eq!(roles(&chain, BOB), vec![role(ALICE, ANY, "view")]);
    // Nor does anybody else take it back.
    for sender in [DELG, BOB] {
        Wrapper::push_from(&chain, sender)
            .tell(BOB, ALICE, 0)
            .match_error(ONLY)?;
    }
    assert_eq!(roles(&chain, BOB), vec![role(ALICE, ANY, "view")]);

    // A person is answered about itself and about an account it may act
    // as; dave is answered nothing of bob, and nobody nothing at all.
    assert_eq!(roles(&chain, DAVE), vec![]);
    assert!(ask(&chain, Some(BOB), ALICE)["errors"].is_null());
    refused(
        &ask(&chain, Some(DAVE), BOB),
        "only an account you may act as",
    );
    refused(
        &ask(&chain, Some(DAVE), ALICE),
        "only an account you may act as",
    );
    refused(&ask(&chain, None, BOB), "sign in");

    // Taken back: the row is gone.
    Wrapper::push_from(&chain, ANY).tell(BOB, ALICE, 0).get()?;
    assert_eq!(roles(&chain, BOB), vec![]);
    assert_eq!(rows(&chain), vec![]);
    Ok(())
}

// FAULT: `set` leaves a row of somebody it no longer names, touches
// another account's rows or another auth service's, or accepts a user
// twice or a level that is none.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn set_replaces_what_the_auth_service_said_of_the_account(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    let grant = |user, level| Grant { user, level };
    let any = Wrapper::push_from(&chain, ANY);
    any.set(ALICE, vec![grant(BOB, APPROVE), grant(CAROL, VIEW)])
        .get()?;
    any.tell(BOB, ERIN, APPROVE).get()?;
    any.set(ALICE, vec![grant(BOB, APPROVE), grant(BOB, VIEW)])
        .match_error("named twice")?;
    any.set(ALICE, vec![grant(BOB, 0)])
        .match_error("a level is")?;
    any.set(ALICE, vec![grant(CAROL, PROPOSE), grant(DAVE, APPROVE)])
        .get()?;
    let mut left = rows(&chain);
    left.sort_by_key(|r| (r.account.value, r.user.value));
    let mut expected = vec![
        row(CAROL, ALICE, ANY, PROPOSE),
        row(DAVE, ALICE, ANY, APPROVE),
        row(BOB, ERIN, ANY, APPROVE),
    ];
    expected.sort_by_key(|r| (r.account.value, r.user.value));
    assert_eq!(left, expected);
    any.set(ALICE, vec![]).get()?;
    assert_eq!(rows(&chain), vec![row(BOB, ERIN, ANY, APPROVE)]);
    Ok(())
}

// FAULT: a row is still answered after the account selected another
// auth service; the former auth service can still write; rows of the
// auth service in force can be cleared; or clearing is unbounded.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn what_a_former_auth_service_said_is_not_answered(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    for (user, account) in [(BOB, ALICE), (CAROL, ALICE), (BOB, ERIN)] {
        Wrapper::push_from(&chain, ANY)
            .tell(user, account, APPROVE)
            .get()?;
    }
    assert_eq!(
        roles(&chain, BOB),
        vec![role(ALICE, ANY, "approve"), role(ERIN, ANY, "approve")]
    );

    // Alice selects auth-delg (owner: dave). Nothing is sent to `roles`.
    auth_delegate::Wrapper::push_from(&chain, ALICE)
        .setOwner(DAVE)
        .get()?;
    accounts::Wrapper::push_from(&chain, ALICE)
        .setAuthServ(DELG)
        .get()?;
    assert_eq!(roles(&chain, BOB), vec![role(ERIN, ANY, "approve")]);
    assert_eq!(roles(&chain, CAROL), vec![]);
    // Dave owns her, and auth-delg has not told: not answered yet.
    assert_eq!(roles(&chain, DAVE), vec![]);
    // The old auth service says nothing more of her; the new one may.
    Wrapper::push_from(&chain, ANY)
        .tell(CAROL, ALICE, APPROVE)
        .match_error(ONLY)?;
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ALICE, 0)
        .match_error(ONLY)?;
    Wrapper::push_from(&chain, DELG)
        .tell(DAVE, ALICE, APPROVE)
        .get()?;
    assert_eq!(roles(&chain, DAVE), vec![role(ALICE, DELG, "approve")]);
    assert_eq!(
        ask(&chain, Some(DAVE), DAVE)["data"]["rolesOf"][0]["owned"],
        true
    );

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
    let mut expected = vec![
        row(BOB, ERIN, ANY, APPROVE),
        row(DAVE, ALICE, DELG, APPROVE),
    ];
    expected.sort_by_key(|r| r.user.value);
    assert_eq!(left, expected);

    // If alice selects auth-any again, nothing it said before is answered:
    // it was cleared.
    accounts::Wrapper::push_from(&chain, ALICE)
        .setAuthServ(ANY)
        .get()?;
    assert_eq!(roles(&chain, BOB), vec![role(ERIN, ANY, "approve")]);
    assert_eq!(roles(&chain, DAVE), vec![]);
    Ok(())
}
