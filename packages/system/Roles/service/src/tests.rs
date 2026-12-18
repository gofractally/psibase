//! `roles` on a tester chain: who may tell a role, what the query
//! service answers while a service holds a slot of the account and once
//! it does not, who is answered, and who is told. Each test names the fault it is there to catch.
//!
//! The auth services that speak here are `auth-any` and `auth-delg`
//! themselves: on the tester chain a transaction may be sent as a system
//! service. (`auth-multi` telling it is in that service's tests.)

#![allow(non_snake_case)]

use crate::tables::{Role, RoleTable};
use crate::{Grant, RolesUi, Wrapper, APPROVE, PROPOSE, SLOT_MANAGER, SLOT_OWNER, VIEW};
use psibase::services::{accounts, auth_any, auth_delegate};
use psibase::*;

const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
const CAROL: AccountNumber = account!("carol");
const DAVE: AccountNumber = account!("dave");
const ERIN: AccountNumber = account!("erin");
const ANY: AccountNumber = auth_any::SERVICE;
const DELG: AccountNumber = auth_delegate::SERVICE;
const ONLY: &str = "only a service says who may act as an account";
const HOLDS: &str = "it still holds a slot of the account";

fn accounts_on_auth_any(chain: &Chain) {
    for name in [ALICE, BOB, CAROL, DAVE, ERIN] {
        chain.new_account(name).unwrap();
    }
}

/// The rows that name one of the test's people, as they are in the
/// table. (Installing a package tells rows too: a service's sub-account
/// is made owned by the service, and auth-delg publishes that.)
fn rows(chain: &Chain) -> Vec<Role> {
    chain
        .open::<_, RoleTable>()
        .get_index_pk()
        .iter()
        .filter(|row| [ALICE, BOB, CAROL, DAVE, ERIN].contains(&row.user))
        .collect()
}

fn row(user: AccountNumber, account: AccountNumber, authService: AccountNumber, level: u8) -> Role {
    Role {
        user,
        account,
        authService,
        level,
        kind: crate::kind_of(authService),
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

// FAULT: an account that is no service writes a row; a service writes
// a row under another's name; a row of a service the account never chose
// is answered, or cannot be removed; or a person's roles are answered to
// somebody else.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn a_service_writes_under_its_own_name_and_is_answered_only_in_a_slot(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    // Not a service: refused.
    for sender in [DAVE, ALICE] {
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
    // A SERVICE ALICE NEVER CHOSE says bob may act as her: the row stands
    // under that service's name, is answered to nobody, and anybody
    // removes it.
    Wrapper::push_from(&chain, DELG)
        .tell(BOB, ALICE, APPROVE)
        .get()?;
    assert_eq!(rows(&chain), vec![row(BOB, ALICE, DELG, APPROVE)]);
    assert_eq!(roles(&chain, BOB), vec![]);
    refused(
        &ask(&chain, Some(BOB), ALICE),
        "only an account you may act as",
    );
    assert_eq!(
        Wrapper::push_from(&chain, ERIN)
            .clear(ALICE, DELG, 10)
            .get()?,
        1
    );
    assert_eq!(rows(&chain), vec![]);
    // (an account that does not exist has no slots: the same)
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, account!("nobody"), APPROVE)
        .get()?;
    assert_eq!(roles(&chain, BOB), vec![]);
    assert_eq!(
        Wrapper::push_from(&chain, ERIN)
            .clear(account!("nobody"), ANY, 10)
            .get()?,
        1
    );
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
    // Nor does anybody else take it back: another service takes back
    // only what stands under its own name (nothing).
    Wrapper::push_from(&chain, DELG).tell(BOB, ALICE, 0).get()?;
    Wrapper::push_from(&chain, BOB)
        .tell(BOB, ALICE, 0)
        .match_error(ONLY)?;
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
// auth service; what the former auth service writes is answered; rows of
// the auth service in force can be cleared; or clearing is unbounded.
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

    // Alice selects auth-delg (owner: dave), which tells the registry so.
    auth_delegate::Wrapper::push_from(&chain, ALICE)
        .setOwner(DAVE)
        .get()?;
    accounts::Wrapper::push_from(&chain, ALICE)
        .setManager(DELG)
        .get()?;
    assert_eq!(roles(&chain, BOB), vec![role(ERIN, ANY, "approve")]);
    assert_eq!(roles(&chain, CAROL), vec![]);
    // Dave owns her: auth-delg published it (FAULT: auth-delg's setOwner
    // does not tell the registry).
    assert_eq!(roles(&chain, DAVE), vec![role(ALICE, DELG, "approve")]);
    // What the old auth service says of her now is written under its
    // name and answered to nobody.
    Wrapper::push_from(&chain, ANY)
        .tell(CAROL, ALICE, VIEW)
        .get()?;
    Wrapper::push_from(&chain, ANY)
        .tell(CAROL, ALICE, APPROVE)
        .get()?;
    assert_eq!(roles(&chain, CAROL), vec![]);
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
        .match_error(HOLDS)?;
    Wrapper::push_from(&chain, ERIN)
        .clear(ERIN, ANY, 10)
        .match_error(HOLDS)?;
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
        .setManager(ANY)
        .get()?;
    assert_eq!(roles(&chain, BOB), vec![role(ERIN, ANY, "approve")]);
    assert_eq!(roles(&chain, DAVE), vec![]);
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
    // auth-delg told the registry (FAULT: its newAccount does not).
    let mut told = rows(&chain);
    told.sort_by_key(|r| r.user.value);
    let mut expected = vec![
        row(ALICE, shop, DELG, APPROVE),
        row(BOB, stall, DELG, APPROVE),
    ];
    expected.sort_by_key(|r| r.user.value);
    assert_eq!(told, expected);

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
        .setManager(ANY)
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
        .setManager(DELG)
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
    // which owns ring1000 (auth-delg refuses only a ring of two). Carol
    // is told a role in it, at propose: she is answered each account of
    // the ring once, at that level and no higher, and the answer ends.
    let ring = [
        account!("ring1000"),
        account!("ring2000"),
        account!("ring3000"),
    ];
    make_owned(&chain, BOB, ring[0], BOB);
    make_owned(&chain, BOB, ring[1], ring[0]);
    make_owned(&chain, BOB, ring[2], ring[1]);
    auth_delegate::Wrapper::push_from(&chain, ring[0])
        .setOwner(ring[2])
        .get()?;
    assert_eq!(answered(&chain, BOB), (vec![], false));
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
    // Then the owned ones, in order of name (the order auth-delg keeps
    // them in too): the first sixty-two of the seventy.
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

/// What `user` is answered about itself: (account, auth service, slot),
/// in the order answered.
fn slots(chain: &Chain, user: AccountNumber) -> Vec<(String, String, String)> {
    chain.finish_block();
    let session = chain.login(user, Wrapper::SERVICE).unwrap();
    let reply: serde_json::Value = chain
        .graphql_auth(
            Wrapper::SERVICE,
            &format!(r#"query {{ rolesOf(who: "{user}") {{ account authService slot }} }}"#),
            &session,
        )
        .unwrap();
    reply["data"]["rolesOf"]
        .as_array()
        .unwrap_or_else(|| panic!("{reply}"))
        .iter()
        .map(|role| {
            (
                role["account"].as_str().unwrap().to_string(),
                role["authService"].as_str().unwrap().to_string(),
                role["slot"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

// FAULT (the two slots of gofractally/psibase#2593): a service that is
// only the account's OWNER is not answered, or its rows can be cleared by
// anybody; an answer does not say which slot the service holds; a
// service that left one slot and keeps the other stops being answered.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn a_row_is_answered_with_the_slots_its_service_holds(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    let slot = |account: AccountNumber, auth: AccountNumber, slot: &str| {
        (account.to_string(), auth.to_string(), slot.to_string())
    };
    // Erin: managed by auth-any (which says bob may act as her), owned
    // through auth-delg by carol.
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ERIN, PROPOSE)
        .get()?;
    assert_eq!(slots(&chain, BOB), vec![slot(ERIN, ANY, "both")]);
    auth_delegate::Wrapper::push_from(&chain, ERIN)
        .setOwner(CAROL)
        .get()?;
    // (named, and not in a slot yet: not answered)
    assert_eq!(slots(&chain, CAROL), vec![]);
    accounts::Wrapper::push_from(&chain, ERIN)
        .setOwner(DELG)
        .get()?;
    assert_eq!(slots(&chain, BOB), vec![slot(ERIN, ANY, "manager")]);
    assert_eq!(slots(&chain, CAROL), vec![slot(ERIN, DELG, "owner")]);
    // Neither service's rows can be cleared: each holds a slot.
    for service in [ANY, DELG] {
        Wrapper::push_from(&chain, DAVE)
            .clear(ERIN, service, 10)
            .match_error(HOLDS)?;
    }
    // A service in the owner slot only still says who may act.
    Wrapper::push_from(&chain, DELG)
        .tell(DAVE, ERIN, VIEW)
        .get()?;
    assert_eq!(slots(&chain, DAVE), vec![slot(ERIN, DELG, "owner")]);

    // Erin makes auth-delg her manager too: it holds both, auth-any
    // neither, and what auth-any said is answered no more and is cleared.
    accounts::Wrapper::push_from(&chain, ERIN)
        .setManager(DELG)
        .get()?;
    assert_eq!(slots(&chain, CAROL), vec![slot(ERIN, DELG, "both")]);
    assert_eq!(slots(&chain, BOB), vec![]);
    assert_eq!(
        Wrapper::push_from(&chain, DAVE)
            .clear(ERIN, ANY, 10)
            .get()?,
        1
    );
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
    slot: u8,
    level: u8,
) -> (Vec<AccountNumber>, RolesUi) {
    (
        vec![user],
        RolesUi::Set {
            user,
            account,
            authService,
            slot,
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
// or removed (by `tell`, `set`, `clear`, or auth-delg publishing an
// owner); somebody else is told; a row written again as it is tells; the
// event says another slot than the service holds.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn the_user_of_a_row_is_told_when_it_is_set_changed_or_removed(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    const BOTH: u8 = SLOT_MANAGER | SLOT_OWNER;
    told(&chain);
    let any = Wrapper::push_from(&chain, ANY);

    any.tell(BOB, ALICE, PROPOSE).get()?;
    assert_eq!(
        told(&chain),
        vec![set_event(BOB, ALICE, ANY, BOTH, PROPOSE)]
    );
    // As it is: nobody is told. Another level: told.
    any.tell(BOB, ALICE, PROPOSE).get()?;
    assert_eq!(told(&chain), vec![]);
    any.tell(BOB, ALICE, VIEW).get()?;
    assert_eq!(told(&chain), vec![set_event(BOB, ALICE, ANY, BOTH, VIEW)]);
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
            set_event(BOB, ALICE, ANY, BOTH, APPROVE),
            set_event(CAROL, ALICE, ANY, BOTH, VIEW)
        ]
    );
    any.set(ALICE, vec![grant(CAROL, VIEW), grant(DAVE, PROPOSE)])
        .get()?;
    assert_eq!(
        told(&chain),
        vec![
            removed_event(BOB, ALICE, ANY),
            set_event(DAVE, ALICE, ANY, BOTH, PROPOSE)
        ]
    );

    // auth-delg publishes an owner: the owner is told, of an account that
    // is this service's (made with it) with both slots, and of one that
    // only named it (erin keeps auth-any) with none: that row is not
    // answered until erin puts auth-delg in a slot, which no event tells.
    let gift = account!("gift0000");
    make_owned(&chain, BOB, gift, ALICE);
    assert_eq!(
        told(&chain),
        vec![set_event(ALICE, gift, DELG, BOTH, APPROVE)]
    );
    auth_delegate::Wrapper::push_from(&chain, ERIN)
        .setOwner(BOB)
        .get()?;
    assert_eq!(told(&chain), vec![set_event(BOB, ERIN, DELG, 0, APPROVE)]);
    // Another owner: the one before is told it is gone, the new one told.
    auth_delegate::Wrapper::push_from(&chain, ERIN)
        .setOwner(CAROL)
        .get()?;
    assert_eq!(
        told(&chain),
        vec![
            removed_event(BOB, ERIN, DELG),
            set_event(CAROL, ERIN, DELG, 0, APPROVE)
        ]
    );
    // The same owner again: nothing.
    auth_delegate::Wrapper::push_from(&chain, ERIN)
        .setOwner(CAROL)
        .get()?;
    assert_eq!(told(&chain), vec![]);
    // Erin makes auth-delg her owner: a row told from then on says so.
    accounts::Wrapper::push_from(&chain, ERIN)
        .setOwner(DELG)
        .get()?;
    assert_eq!(told(&chain), vec![]);
    Wrapper::push_from(&chain, DELG)
        .tell(DAVE, ERIN, VIEW)
        .get()?;
    assert_eq!(
        told(&chain),
        vec![set_event(DAVE, ERIN, DELG, SLOT_OWNER, VIEW)]
    );

    // `clear`: each user whose row goes is told.
    Wrapper::push_from(&chain, DELG)
        .tell(BOB, DAVE, VIEW)
        .get()?;
    told(&chain);
    Wrapper::push_from(&chain, ERIN)
        .clear(DAVE, DELG, 10)
        .get()?;
    assert_eq!(told(&chain), vec![removed_event(BOB, DAVE, DELG)]);
    Ok(())
}

/// What anybody is answered (no session).
fn anybody(chain: &Chain, query: &str) -> serde_json::Value {
    chain.finish_block();
    chain.graphql_auth(Wrapper::SERVICE, query, "").unwrap()
}

// FAULT: who may act as an account is refused somebody; rows of a
// service that holds no slot are answered; a row does not say its
// service's slot; a list is answered out of order, or without a place for
// an account that does not exist, or longer than 64.
#[psibase::test_case(packages("Roles", "AuthDelegate"))]
fn who_may_act_as_an_account_is_answered_to_anybody(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    accounts_on_auth_any(&chain);
    // Erin: managed by auth-any (bob may propose), owned through
    // auth-delg by bob too. Two services, two slots, one person: two rows
    // that differ in the service.
    Wrapper::push_from(&chain, ANY)
        .tell(BOB, ERIN, PROPOSE)
        .get()?;
    auth_delegate::Wrapper::push_from(&chain, ERIN)
        .setOwner(BOB)
        .get()?;
    accounts::Wrapper::push_from(&chain, ERIN)
        .setOwner(DELG)
        .get()?;
    // Alice: a service she never chose names carol; and auth-any dave.
    Wrapper::push_from(&chain, DELG)
        .tell(CAROL, ALICE, APPROVE)
        .get()?;
    Wrapper::push_from(&chain, ANY)
        .tell(DAVE, ALICE, VIEW)
        .get()?;
    let fields = "user authService slot level owned";
    let erin = serde_json::json!([
        {"user": "bob", "authService": "auth-any", "slot": "manager", "level": "propose", "owned": false},
        {"user": "bob", "authService": "auth-delg", "slot": "owner", "level": "approve", "owned": true},
    ]);
    let alice = serde_json::json!([
        {"user": "dave", "authService": "auth-any", "slot": "both", "level": "view", "owned": false},
    ]);
    let reply = anybody(
        &chain,
        &format!(r#"query {{ actorsOf(account: "erin") {{ {fields} }} }}"#),
    );
    assert_eq!(reply["data"]["actorsOf"], erin, "{reply}");
    let reply = anybody(
        &chain,
        &format!(r#"query {{ actorsOf(account: "nobody") {{ {fields} }} }}"#),
    );
    assert!(
        reply["data"]["actorsOf"].is_null() && reply["errors"].is_null(),
        "{reply}"
    );
    // In the order asked, an account that is none in its place.
    let reply = anybody(
        &chain,
        &format!(
            r#"query {{ actorsOfEach(accounts: ["alice", "nobody", "erin", "carol"]) {{ {fields} }} }}"#
        ),
    );
    assert_eq!(
        reply["data"]["actorsOfEach"],
        serde_json::json!([alice, null, erin, []]),
        "{reply}"
    );
    let many = vec![r#""alice""#; 65].join(",");
    let reply = anybody(
        &chain,
        &format!(r#"query {{ actorsOfEach(accounts: [{many}]) {{ user }} }}"#),
    );
    assert!(
        reply["errors"].to_string().contains("at most 64 accounts"),
        "{reply}"
    );
    // Bob holds one role as erin in `rolesOf` (the account is one role):
    // the one held by membership.
    assert_eq!(roles(&chain, BOB), vec![role(ERIN, ANY, "propose")]);
    Ok(())
}
