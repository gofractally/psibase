//! `roles` on a tester chain: who may tell a role (the account's auth
//! service, while it is that, and nobody else), what the query service
//! answers once the account has another auth service, who is answered,
//! and who is told. Each test names the fault it is there to catch.
//!
//! The auth services that speak here are `auth-any` and `auth-delg`
//! themselves: on the tester chain a transaction may be sent as a system
//! service. (`auth-multi` telling it is in that service's tests.)

#![allow(non_snake_case)]

use crate::tables::{Role, RoleTable};
use crate::{Grant, RolesUi, Wrapper, APPROVE, MAX_SET, PROPOSE, VIEW};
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
const STILL: &str = "still the account's auth service";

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
// service, a user, the account itself) gives or takes a role, and the row
// is written or its user told; what the account's auth service says is
// not written, or its user is not told; or a person's roles are answered
// to somebody else.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn only_the_accounts_auth_service_says_its_roles(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    told(&chain);
    // Another auth service (one alice never selected), a user, alice
    // herself: refused.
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
    // Nothing was written, nobody was told, nothing is answered.
    assert_eq!(rows(&chain), vec![]);
    assert_eq!(told(&chain), vec![]);
    assert_eq!(roles(&chain, BOB), vec![]);
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ALICE, 4)
        .match_error("a level is")?;

    // Her auth service says it: written, told to bob, answered.
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ALICE, PROPOSE)
        .get()?;
    assert_eq!(rows(&chain), vec![row(BOB, ALICE, ANY, PROPOSE)]);
    assert_eq!(told(&chain), vec![set_event(BOB, ALICE, ANY, PROPOSE)]);
    assert_eq!(roles(&chain, BOB), vec![role(ALICE, ANY, "propose")]);
    // Told again at another level: the one row, changed.
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ALICE, VIEW)
        .get()?;
    assert_eq!(roles(&chain, BOB), vec![role(ALICE, ANY, "view")]);
    // Nor does anybody else take it back: the row stays, and bob is told
    // of the change his auth service made and of nothing else.
    for sender in [DELG, BOB] {
        Wrapper::push_from(&chain, sender)
            .tell(BOB, ALICE, 0)
            .match_error(ONLY)?;
        Wrapper::push_from(&chain, sender)
            .set(ALICE, vec![])
            .match_error(ONLY)?;
    }
    assert_eq!(rows(&chain), vec![row(BOB, ALICE, ANY, VIEW)]);
    assert_eq!(told(&chain), vec![set_event(BOB, ALICE, ANY, VIEW)]);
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
// auth service; the former auth service can still write, or tells
// somebody; the service the account selected cannot write, or its user is
// not told; rows of the auth service in force can be cleared, or those of
// the one that left cannot; or clearing is unbounded.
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
    told(&chain);
    assert_eq!(roles(&chain, BOB), vec![role(ERIN, ANY, "approve")]);
    assert_eq!(roles(&chain, CAROL), vec![]);
    // Dave owns her: that is read from auth-delg, which told nothing.
    assert_eq!(roles(&chain, DAVE), vec![role(ALICE, DELG, "approve")]);
    // The old auth service says nothing more of her: it neither gives,
    // changes, takes back nor replaces, and nobody is told.
    Wrapper::push_from(&chain, ANY)
        .tell(CAROL, ALICE, APPROVE)
        .match_error(ONLY)?;
    Wrapper::push_from(&chain, ANY)
        .tell(ERIN, ALICE, VIEW)
        .match_error(ONLY)?;
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ALICE, 0)
        .match_error(ONLY)?;
    Wrapper::push_from(&chain, ANY)
        .set(ALICE, vec![])
        .match_error(ONLY)?;
    assert_eq!(told(&chain), vec![]);
    // The one she selected may, and its user is told.
    Wrapper::push_from(&chain, DELG)
        .tell(DAVE, ALICE, APPROVE)
        .get()?;
    assert_eq!(told(&chain), vec![set_event(DAVE, ALICE, DELG, APPROVE)]);
    assert_eq!(roles(&chain, DAVE), vec![role(ALICE, DELG, "approve")]);
    assert_eq!(
        ask(&chain, Some(DAVE), DAVE)["data"]["rolesOf"][0]["owned"],
        true
    );

    // The old rows are all still there, as they were; only the reads
    // leave them out.
    let mut all = rows(&chain);
    all.sort_by_key(|r| (r.account.value, r.authService.value, r.user.value));
    let mut expected = vec![
        row(BOB, ALICE, ANY, APPROVE),
        row(CAROL, ALICE, ANY, APPROVE),
        row(DAVE, ALICE, DELG, APPROVE),
        row(BOB, ERIN, ANY, APPROVE),
    ];
    expected.sort_by_key(|r| (r.account.value, r.authService.value, r.user.value));
    assert_eq!(all, expected);

    // Anybody clears them, so many at a time; of the auth service that is
    // the account's now, nothing.
    Wrapper::push_from(&chain, ERIN)
        .clear(ALICE, DELG, 10)
        .match_error(STILL)?;
    Wrapper::push_from(&chain, ERIN)
        .clear(ERIN, ANY, 10)
        .match_error(STILL)?;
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

// A HOLD STOPS ACTING, NOT READING, AND TAKES NOTHING OF THE ACCOUNT'S.
// While the accounts service holds alice (`accounts::freeze`) her auth
// service is still hers: nobody clears a role it told, and the roles are
// answered as before. Alice sends nothing, and still reads: the sign-in
// she made before the hold goes on, and she signs in anew.
//
// FAULT: an account held by giving it another auth service, or by moving
// its `authSequence` (a stranger then clears every role the account's
// auth service told, and the release finds none; her sign-ins end); or a
// held account refused a sign-in.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn a_hold_leaves_the_accounts_roles_and_its_sign_ins(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    for (user, account) in [(BOB, ALICE), (CAROL, ALICE), (ALICE, ERIN)] {
        Wrapper::push_from(&chain, ANY)
            .tell(user, account, APPROVE)
            .get()?;
    }
    let told_rows = rows(&chain);
    assert_eq!(told_rows.len(), 3);
    let hers = vec![role(ERIN, ANY, "approve")];
    assert_eq!(roles(&chain, ALICE), hers);
    // A sign-in of alice from before the hold, and what it reads.
    let session = chain.login(ALICE, Wrapper::SERVICE).unwrap();
    let read_as_before = || -> serde_json::Value {
        chain.finish_block();
        let query =
            format!(r#"query {{ rolesOf(who: "{ALICE}") {{ account authService level owned }} }}"#);
        chain
            .graphql_auth(Wrapper::SERVICE, &query, &session)
            .unwrap()
    };
    let before = read_as_before();
    assert_eq!(before["data"]["rolesOf"].as_array().map(Vec::len), Some(1));

    accounts::Wrapper::push(&chain)
        .freeze(vec![ALICE], None)
        .get()?;
    // She sends nothing.
    accounts::Wrapper::push_from(&chain, ALICE)
        .setAuthServ(ANY)
        .match_error("alice is held")?;
    // Nobody clears what her auth service told, and it is answered.
    for sender in [DAVE, ANY, accounts::SERVICE] {
        Wrapper::push_from(&chain, sender)
            .clear(ALICE, ANY, 10)
            .match_error(STILL)?;
    }
    assert_eq!(rows(&chain), told_rows);
    // (bob's own, and erin's through alice)
    assert_eq!(
        roles(&chain, BOB),
        vec![role(ALICE, ANY, "approve"), role(ERIN, ANY, "approve")]
    );
    // She reads: by the sign-in she had, and by a new one.
    assert_eq!(read_as_before(), before);
    assert_eq!(roles(&chain, ALICE), hers);

    accounts::Wrapper::push(&chain)
        .unfreeze(vec![ALICE], None)
        .get()?;
    assert_eq!(rows(&chain), told_rows);
    assert_eq!(read_as_before(), before);
    assert_eq!(roles(&chain, ALICE), hers);
    accounts::Wrapper::push_from(&chain, ALICE)
        .setAuthServ(ANY)
        .get()?;
    Ok(())
}

/// What `user` is answered about itself, whole: each row as (account,
/// auth service, level, owned, via), in the order answered, and whether
/// the last row says that rows were left out.
fn answered(
    chain: &Chain,
    user: AccountNumber,
) -> (Vec<(String, String, String, bool, String)>, bool) {
    chain.finish_block();
    let session = chain.login(user, Wrapper::SERVICE).unwrap();
    let reply: serde_json::Value = chain
        .graphql_auth(
            Wrapper::SERVICE,
            &format!(
                r#"query {{ rolesOf(who: "{user}") {{ account authService level owned via more }} }}"#
            ),
            &session,
        )
        .unwrap();
    let rows = reply["data"]["rolesOf"]
        .as_array()
        .unwrap_or_else(|| panic!("{reply}"));
    // (`more` is said on the last row and on no other.)
    for row in rows.iter().rev().skip(1) {
        assert!(row["more"].is_null(), "{reply}");
    }
    (
        rows.iter()
            .map(|row| {
                (
                    row["account"].as_str().unwrap().to_string(),
                    row["authService"].as_str().unwrap().to_string(),
                    row["level"].as_str().unwrap().to_string(),
                    row["owned"].as_bool().unwrap(),
                    row["via"].as_str().unwrap_or("").to_string(),
                )
            })
            .collect(),
        rows.last().is_some_and(|row| row["more"] == true),
    )
}

fn owned_row(
    account: AccountNumber,
    level: &str,
    via: Option<AccountNumber>,
) -> (String, String, String, bool, String) {
    (
        account.to_string(),
        DELG.to_string(),
        level.to_string(),
        true,
        via.map(|via| via.to_string()).unwrap_or_default(),
    )
}

/// `name` is made, owned by `owner`, by `maker` (anybody may).
fn make_owned(chain: &Chain, maker: AccountNumber, name: AccountNumber, owner: AccountNumber) {
    auth_delegate::Wrapper::push_from(chain, maker)
        .newAccount(name, owner, accounts::NewAccountMode::RequireNew)
        .get()
        .unwrap();
}

// FAULT: an account a person owns is not offered to them; an account
// not owned by the person is offered; an account that left auth-delg is
// still offered because its row there remains.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn a_person_is_offered_the_accounts_they_own_and_no_others(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    let (shop, stall) = (account!("shop0000"), account!("stall000"));
    make_owned(&chain, ALICE, shop, ALICE);
    make_owned(&chain, BOB, stall, BOB);
    // Nothing was told to the registry: ownership is read.
    assert_eq!(rows(&chain), vec![]);

    assert_eq!(
        answered(&chain, ALICE),
        (vec![owned_row(shop, "approve", None)], false)
    );
    assert_eq!(
        answered(&chain, BOB),
        (vec![owned_row(stall, "approve", None)], false)
    );
    assert_eq!(answered(&chain, CAROL), (vec![], false));
    // The owner is answered about the account itself (the role in use);
    // somebody else is not.
    assert!(ask(&chain, Some(ALICE), shop)["errors"].is_null());
    refused(
        &ask(&chain, Some(BOB), shop),
        "only an account you may act as",
    );

    // The shop selects another auth service: its row in auth-delg stays,
    // and it is offered no more.
    accounts::Wrapper::push_from(&chain, shop)
        .setAuthServ(ANY)
        .get()?;
    assert_eq!(
        auth_delegate::Wrapper::push_from(&chain, ALICE)
            .getOwner(shop)
            .get()?,
        Some(ALICE)
    );
    assert_eq!(answered(&chain, ALICE), (vec![], false));
    refused(
        &ask(&chain, Some(ALICE), shop),
        "only an account you may act as",
    );
    Ok(())
}

// TODAY'S FACT, pinned so that a change of it must touch this test: an
// account that names a person its owner WITHOUT ANY ACT OF THAT PERSON
// (anybody may make one: auth-delg::newAccount; or give theirs away:
// setOwner) IS offered to that person.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn an_account_that_names_a_person_its_owner_unasked_is_offered(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    let gift = account!("gift0000");
    make_owned(&chain, BOB, gift, ALICE);
    assert_eq!(
        answered(&chain, ALICE),
        (vec![owned_row(gift, "approve", None)], false)
    );
    assert_eq!(answered(&chain, BOB), (vec![], false));
    // And an existing account that gives itself to her.
    auth_delegate::Wrapper::push_from(&chain, DAVE)
        .setOwner(ALICE)
        .get()?;
    accounts::Wrapper::push_from(&chain, DAVE)
        .setAuthServ(DELG)
        .get()?;
    let (mut offered, more) = answered(&chain, ALICE);
    offered.sort();
    let mut expected = vec![
        owned_row(DAVE, "approve", None),
        owned_row(gift, "approve", None),
    ];
    expected.sort();
    assert_eq!((offered, more), (expected, false));
    Ok(())
}

// FAULT: a chain of owners is not followed, or is followed without end
// (deeper than five, or round a cycle); an account owned through a role
// is answered above that role's level; an account reached through another
// does not say which.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn chains_of_owners_are_followed_and_bounded(chain: psibase::Chain) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    // alice > own10000 > own20000 > ... > own70000
    let names = [
        account!("own10000"),
        account!("own20000"),
        account!("own30000"),
        account!("own40000"),
        account!("own50000"),
        account!("own60000"),
        account!("own70000"),
    ];
    let mut owner = ALICE;
    for name in names {
        make_owned(&chain, ALICE, name, owner);
        owner = name;
    }
    // Five levels, each reached through the one before; the sixth and
    // seventh are not answered.
    let expected: Vec<_> = (0..5)
        .map(|i| owned_row(names[i], "approve", (i > 0).then(|| names[i - 1])))
        .collect();
    assert_eq!(answered(&chain, ALICE), (expected, false));

    // A cycle of owners: ring1000 owns ring2000, which owns ring3000,
    // which would own ring1000: auth-delg refuses a ring of any length
    // (gofractally/psibase#2666). Carol is told a role at the first, at
    // propose: she is answered each account of the chain once, at that
    // level and no higher, and the answer ends.
    let ring = [
        account!("ring1000"),
        account!("ring2000"),
        account!("ring3000"),
    ];
    make_owned(&chain, BOB, ring[0], BOB);
    make_owned(&chain, BOB, ring[1], ring[0]);
    make_owned(&chain, BOB, ring[2], ring[1]);
    assert!(auth_delegate::Wrapper::push_from(&chain, ring[0])
        .setOwner(ring[2])
        .get()
        .is_err_and(|e| e.to_string().contains("circular ownership")));
    Wrapper::push_from(&chain, DELG)
        .tell(CAROL, ring[0], PROPOSE)
        .get()?;
    assert_eq!(
        answered(&chain, CAROL),
        (
            vec![
                owned_row(ring[0], "propose", None),
                owned_row(ring[1], "propose", Some(ring[0])),
                owned_row(ring[2], "propose", Some(ring[1])),
            ],
            false
        )
    );
    Ok(())
}

// FAULT: accounts that only name a person their owner push a role an
// auth service told out of the answer; more rows than the bound are
// answered; or a cut answer does not say that it was cut.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn owned_accounts_never_take_the_place_of_a_told_role(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    // Seventy accounts name alice their owner (made by bob), all of them
    // before "erin" by name; and a role told for her comes late by name.
    for i in 0..70u32 {
        let name = AccountNumber::from_exact(&format!("a{:07}", i)).unwrap();
        make_owned(&chain, BOB, name, ALICE);
    }
    Wrapper::push_from(&chain, ANY)
        .tell(ALICE, ERIN, APPROVE)
        .get()?;
    // dave is told a role as erin: reached through erin, a told role too.
    Wrapper::push_from(&chain, ANY)
        .tell(ERIN, DAVE, VIEW)
        .get()?;
    let (rows, more) = answered(&chain, ALICE);
    assert_eq!(rows.len(), 64);
    assert!(more, "a cut answer says so");
    assert_eq!(
        rows[0],
        (
            ERIN.to_string(),
            ANY.to_string(),
            "approve".to_string(),
            false,
            String::new()
        )
    );
    assert_eq!(
        rows[1],
        (
            DAVE.to_string(),
            ANY.to_string(),
            "view".to_string(),
            false,
            ERIN.to_string()
        )
    );
    // Then the owned ones, in the order auth-delg keeps them (the same
    // at every asking): the first sixty-two of the seventy.
    let kept = auth_delegate::Wrapper::push_from(&chain, BOB)
        .ownedBy(ALICE, AccountNumber::new(0), 64)
        .get()?;
    assert_eq!(kept.len(), 64);
    let expected: Vec<_> = kept[..62]
        .iter()
        .map(|account| owned_row(*account, "approve", None))
        .collect();
    assert_eq!(rows[2..], expected[..]);
    // An answer that is whole does not say "more".
    assert_eq!(answered(&chain, ERIN).1, false);
    Ok(())
}

// TODAY'S BEHAVIOUR OF THE BOUND, pinned so that a change of it must touch
// this test (a person's own roles first, or rows the person has not
// acknowledged last, would be such a change). Of the rows that name a
// person, the first 64 (`roles+1`: `MAX_ROLES`) BY ACCOUNT NUMBER are
// read, whoever wrote them and whenever. A row among them that is no
// longer answered (its account selected another auth service) takes its
// place in the read and is left out of the answer. The rows after the
// 64th are not looked at. The answer says that it was cut.
//
// FAULT: other rows than the first by account number are answered, or in
// another order; a row that is not answered takes no place in the read;
// a cut answer does not say that it was cut, or a whole one says it was.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn a_person_named_by_more_accounts_than_the_bound_is_answered_the_first_by_account_number(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    // Sixty-six accounts, made in an order that is not their numbers', and
    // the auth service of each says bob may view it.
    let mut named: Vec<AccountNumber> = (0..66u32)
        .map(|i| AccountNumber::from_exact(&format!("r{:07}", (i * 37) % 66)).unwrap())
        .collect();
    for name in &named {
        chain.new_account(*name).unwrap();
        Wrapper::push_from(&chain, ANY)
            .tell(BOB, *name, VIEW)
            .get()?;
    }
    named.sort_by_key(|name| name.value);
    let as_answered = |names: &[AccountNumber]| -> Vec<_> {
        names
            .iter()
            .map(|name| {
                (
                    name.to_string(),
                    ANY.to_string(),
                    "view".to_string(),
                    false,
                    String::new(),
                )
            })
            .collect()
    };
    // The first sixty-four by account number, in that order, and "more".
    assert_eq!(answered(&chain, BOB), (as_answered(&named[..64]), true));

    // The first of them selects another auth service. Its row is still
    // read, in its place, and left out: sixty-three are answered, and the
    // sixty-fifth does not move up.
    let first = named[0];
    auth_delegate::Wrapper::push_from(&chain, first)
        .setOwner(CAROL)
        .get()?;
    accounts::Wrapper::push_from(&chain, first)
        .setAuthServ(DELG)
        .get()?;
    assert_eq!(answered(&chain, BOB), (as_answered(&named[1..64]), true));

    // Its row cleared, the read begins at the second: the sixty-fifth is
    // answered, the sixty-sixth is not, and the answer still says "more".
    assert_eq!(
        Wrapper::push_from(&chain, ERIN)
            .clear(first, ANY, 10)
            .get()?,
        1
    );
    assert_eq!(answered(&chain, BOB), (as_answered(&named[1..65]), true));
    // Sixty-four rows left: whole, and it does not say "more".
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, named[65], 0)
        .get()?;
    assert_eq!(answered(&chain, BOB), (as_answered(&named[1..65]), false));
    Ok(())
}

/// The registry's UI events since this was last asked: each with its
/// readers.
fn told(chain: &Chain) -> Vec<(Vec<AccountNumber>, RolesUi)> {
    chain.start_block();
    chain
        .take_events()
        .iter()
        .filter(|e| e.service == Wrapper::SERVICE && e.kind == 0)
        .map(|e| {
            let event = unpack_event(&e.event).expect("a UI event");
            (
                event.readers.expect("readers, never the public"),
                RolesUi::decode(event.r#type, &event.data).expect("a declared event"),
            )
        })
        .collect()
}

fn set_event(
    user: AccountNumber,
    account: AccountNumber,
    authService: AccountNumber,
    level: u8,
) -> (Vec<AccountNumber>, RolesUi) {
    (
        vec![user],
        RolesUi::Set {
            user,
            account,
            authService,
            level,
            owned: authService == DELG,
        },
    )
}

fn removed_event(
    user: AccountNumber,
    account: AccountNumber,
    authService: AccountNumber,
) -> (Vec<AccountNumber>, RolesUi) {
    (
        vec![user],
        RolesUi::Removed {
            user,
            account,
            authService,
        },
    )
}

// FAULT: the user a row names is not told when the row is set, changed
// or removed (by `tell`, `set` or `clear`); somebody else is told (the
// account, the writer, whoever cleared, the others a `set` names); a row
// written again as it is tells; a row that was not there is told gone;
// an event does not say what was written.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn the_user_of_a_row_is_told_when_it_is_set_changed_or_removed(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    told(&chain);
    let any = Wrapper::push_from(&chain, ANY);

    any.tell(BOB, ALICE, PROPOSE).get()?;
    assert_eq!(told(&chain), vec![set_event(BOB, ALICE, ANY, PROPOSE)]);
    // As it is: nobody is told. Another level: told.
    any.tell(BOB, ALICE, PROPOSE).get()?;
    assert_eq!(told(&chain), vec![]);
    any.tell(BOB, ALICE, VIEW).get()?;
    assert_eq!(told(&chain), vec![set_event(BOB, ALICE, ANY, VIEW)]);
    any.tell(BOB, ALICE, 0).get()?;
    assert_eq!(told(&chain), vec![removed_event(BOB, ALICE, ANY)]);
    // Not there: nobody is told.
    any.tell(BOB, ALICE, 0).get()?;
    assert_eq!(told(&chain), vec![]);

    // `set`: who is new or changed is told so, who is no longer named is
    // told it is gone, who stays as it was is told nothing.
    let grant = |user, level| Grant { user, level };
    any.set(ALICE, vec![grant(BOB, APPROVE), grant(CAROL, VIEW)])
        .get()?;
    assert_eq!(
        told(&chain),
        vec![
            set_event(BOB, ALICE, ANY, APPROVE),
            set_event(CAROL, ALICE, ANY, VIEW)
        ]
    );
    any.set(ALICE, vec![grant(CAROL, VIEW), grant(DAVE, PROPOSE)])
        .get()?;
    assert_eq!(
        told(&chain),
        vec![
            removed_event(BOB, ALICE, ANY),
            set_event(DAVE, ALICE, ANY, PROPOSE)
        ]
    );

    // A row of auth-delg says `owned`. (The shop is made owned by alice:
    // auth-delg is its auth service.)
    let shop = account!("shop0000");
    make_owned(&chain, BOB, shop, ALICE);
    assert_eq!(told(&chain), vec![]);
    Wrapper::push_from(&chain, DELG)
        .tell(DAVE, shop, VIEW)
        .get()?;
    assert_eq!(told(&chain), vec![set_event(DAVE, shop, DELG, VIEW)]);
    // A service that is not the account's auth service is refused, and
    // nobody is told.
    Wrapper::push_from(&chain, DELG)
        .tell(DAVE, ERIN, VIEW)
        .match_error(ONLY)?;
    assert_eq!(told(&chain), vec![]);

    // `clear`: once the shop has selected another auth service, each user
    // whose row goes is told, and not whoever cleared.
    Wrapper::push_from(&chain, DELG)
        .tell(BOB, shop, PROPOSE)
        .get()?;
    accounts::Wrapper::push_from(&chain, shop)
        .setAuthServ(ANY)
        .get()?;
    told(&chain);
    assert_eq!(
        Wrapper::push_from(&chain, CAROL)
            .clear(shop, DELG, 10)
            .get()?,
        2
    );
    let mut gone = told(&chain);
    gone.sort_by_key(|(readers, _)| readers[0].value);
    let mut expected = vec![
        removed_event(BOB, shop, DELG),
        removed_event(DAVE, shop, DELG),
    ];
    expected.sort_by_key(|(readers, _)| readers[0].value);
    assert_eq!(gone, expected);
    Ok(())
}

// TODAY'S FACT, pinned so that a change of it must touch this test: NO
// EVENT OF THE REGISTRY says that an account selected another auth
// service (the rows of the one it left are no longer answered, those of
// the one it selected are), or that an account was given an owner in
// auth-delg. Whoever shows a person their roles has to ask again for
// these (the client plugin's `refresh`).
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn nobody_is_told_that_an_account_selected_another_auth_service_or_owner(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ALICE, APPROVE)
        .get()?;
    told(&chain);
    // An account is made that names carol its owner; alice names dave
    // hers and selects auth-delg.
    let gift = account!("gift0000");
    make_owned(&chain, BOB, gift, CAROL);
    auth_delegate::Wrapper::push_from(&chain, ALICE)
        .setOwner(DAVE)
        .get()?;
    accounts::Wrapper::push_from(&chain, ALICE)
        .setAuthServ(DELG)
        .get()?;
    // Nobody was told, and what each is answered changed.
    assert_eq!(told(&chain), vec![]);
    assert_eq!(roles(&chain, BOB), vec![]);
    assert_eq!(roles(&chain, CAROL), vec![role(gift, DELG, "approve")]);
    assert_eq!(roles(&chain, DAVE), vec![role(ALICE, DELG, "approve")]);
    Ok(())
}

/// What anybody is answered (no session).
fn anybody(chain: &Chain, query: &str) -> serde_json::Value {
    chain.finish_block();
    chain.graphql_auth(Wrapper::SERVICE, query, "").unwrap()
}

// FAULT: who may act as an account is refused somebody; rows of a
// service that is not the account's auth service are answered; the owner
// of an owned account is left out, is answered twice, or is still
// answered after the account left auth-delg; a list is answered out of
// order, or without a place for an account that does not exist, or longer
// than 64; more rows than the bound are answered, or a cut answer does
// not say that it was cut.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn who_may_act_as_an_account_is_answered_to_anybody(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    // Erin: her auth service says bob may propose.
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ERIN, PROPOSE)
        .get()?;
    // Alice: auth-delg was her auth service once (owner: erin) and named
    // carol then; she selected auth-any again, which names dave. What
    // auth-delg said and whom it has as her owner are still there.
    auth_delegate::Wrapper::push_from(&chain, ALICE)
        .setOwner(ERIN)
        .get()?;
    accounts::Wrapper::push_from(&chain, ALICE)
        .setAuthServ(DELG)
        .get()?;
    Wrapper::push_from(&chain, DELG)
        .tell(CAROL, ALICE, APPROVE)
        .get()?;
    accounts::Wrapper::push_from(&chain, ALICE)
        .setAuthServ(ANY)
        .get()?;
    Wrapper::push_from(&chain, ANY)
        .tell(DAVE, ALICE, VIEW)
        .get()?;
    // The shop and the stall: owned by alice, who is read from auth-delg.
    // Of the stall auth-delg also told a row that names her, lower.
    let (shop, stall) = (account!("shop0000"), account!("stall000"));
    make_owned(&chain, BOB, shop, ALICE);
    make_owned(&chain, BOB, stall, ALICE);
    Wrapper::push_from(&chain, DELG)
        .tell(ALICE, stall, PROPOSE)
        .get()?;

    let fields = "user authService level owned more";
    let actor = |user: &str, auth: &str, level: &str, owned: bool| serde_json::json!({"user": user, "authService": auth, "level": level, "owned": owned, "more": null});
    let erin = serde_json::json!([actor("bob", "auth-any", "propose", false)]);
    let alice = serde_json::json!([actor("dave", "auth-any", "view", false)]);
    let of_shop = serde_json::json!([actor("alice", "auth-delg", "approve", true)]);
    let of_stall = serde_json::json!([actor("alice", "auth-delg", "propose", true)]);
    let actors_of = |account: &str| {
        let reply = anybody(
            &chain,
            &format!(r#"query {{ actorsOf(account: "{account}") {{ {fields} }} }}"#),
        );
        assert!(reply["errors"].is_null(), "{reply}");
        reply["data"]["actorsOf"].clone()
    };
    assert_eq!(actors_of("erin"), erin);
    assert_eq!(actors_of("alice"), alice);
    assert_eq!(actors_of("shop0000"), of_shop);
    // (the owner auth-delg names is answered once: the row it told)
    assert_eq!(actors_of("stall000"), of_stall);
    assert_eq!(actors_of("carol"), serde_json::json!([]));
    assert!(actors_of("nobody").is_null());
    // In the order asked, an account that is none in its place.
    let reply = anybody(
        &chain,
        &format!(
            r#"query {{ actorsOfEach(accounts: ["alice", "nobody", "shop0000", "erin", "carol"]) {{ {fields} }} }}"#
        ),
    );
    assert_eq!(
        reply["data"]["actorsOfEach"],
        serde_json::json!([alice, null, of_shop, erin, []]),
        "{reply}"
    );
    let many = |count: usize| vec![r#""alice""#; count].join(",");
    let reply = anybody(
        &chain,
        &format!(
            r#"query {{ actorsOfEach(accounts: [{}]) {{ user }} }}"#,
            many(64)
        ),
    );
    assert_eq!(
        reply["data"]["actorsOfEach"].as_array().map(Vec::len),
        Some(64),
        "{reply}"
    );
    let reply = anybody(
        &chain,
        &format!(
            r#"query {{ actorsOfEach(accounts: [{}]) {{ user }} }}"#,
            many(65)
        ),
    );
    assert!(
        reply["errors"].to_string().contains("at most 64 accounts"),
        "{reply}"
    );

    // The shop selects another auth service: its row in auth-delg stays,
    // and its owner may act as it no more.
    accounts::Wrapper::push_from(&chain, shop)
        .setAuthServ(ANY)
        .get()?;
    assert_eq!(actors_of("shop0000"), serde_json::json!([]));

    // More rows than one `set` holds (told one at a time): the first
    // `MAX_SET` in the index's order, and the last says there are more.
    for i in 0..=MAX_SET {
        let user = AccountNumber::from_exact(&format!("u{:07}", i)).unwrap();
        Wrapper::push_from(&chain, ANY)
            .tell(user, CAROL, VIEW)
            .get()?;
    }
    let cut = actors_of("carol");
    let cut = cut.as_array().unwrap();
    assert_eq!(cut.len(), MAX_SET);
    assert_eq!(cut[MAX_SET - 1]["more"], true);
    assert!(cut[..MAX_SET - 1].iter().all(|row| row["more"].is_null()));
    // One fewer: whole, and it does not say "more".
    Wrapper::push_from(&chain, ANY)
        .tell(AccountNumber::from_exact("u0000000").unwrap(), CAROL, 0)
        .get()?;
    let whole = actors_of("carol");
    let whole = whole.as_array().unwrap();
    assert_eq!(whole.len(), MAX_SET);
    assert!(whole.iter().all(|row| row["more"].is_null()));
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `Set { alice, larimerllc, auth-multi, level 2, owned }`: the record's
/// size, the three accounts, the level, owned.
const SET: &str = "1a00000000008f170900003af1f356a22f009868cb4d843c0b0201";
/// `Removed { alice, larimerllc, auth-delg }`: the record's size, the three
/// accounts.
const REMOVED: &str = "1800000000008f170900003af1f356a22f000028db30843c0b";

// FAULT: an event's number is changed, or a member of its record is moved,
// added, removed or retyped. A client plugin that is already on people's
// devices knows an event by its number and reads its record as it was
// packed: the bytes are what it was built against.
#[test]
fn an_event_is_its_number_and_these_bytes() {
    let set = RolesUi::Set {
        user: ALICE,
        account: account!("larimerllc"),
        authService: account!("auth-multi"),
        level: 2,
        owned: true,
    };
    assert_eq!(RolesUi::MASK, 0b11);
    assert_eq!(set.ui_event_bit(), 0);
    assert_eq!(hex(&set.clone().into_data()), SET);
    assert_eq!(
        RolesUi::decode(1 << 0, &set.clone().into_data()),
        Some(set.clone())
    );
    // By its number and by nothing else: the other event's number does not
    // read it.
    assert_eq!(RolesUi::decode(1 << 1, &set.into_data()), None);

    let removed = RolesUi::Removed {
        user: ALICE,
        account: account!("larimerllc"),
        authService: DELG,
    };
    assert_eq!(removed.ui_event_bit(), 1);
    assert_eq!(hex(&removed.clone().into_data()), REMOVED);
    assert_eq!(
        RolesUi::decode(1 << 1, &removed.clone().into_data()),
        Some(removed)
    );
}
