//! The plugin's query text and answer parsing, held to answers as the
//! registry's query service writes them.

use roles_client_plugin::{read_roles, roles_query};

const ANSWER: &str = r#"{"data":{"rolesOf":[{"account":"larimerllc","authService":"auth-multi","level":"approve","slot":"both","public":false,"owned":false,"via":null,"deeper":true,"waiting":2,"ready":1},{"account":"tradeunion","authService":"union-vote","level":"propose","public":true,"owned":false,"via":"larimerllc","deeper":false,"waiting":0,"ready":0}]}}"#;

#[test]
fn rows_are_read_as_the_registry_wrote_them() {
    let roles = read_roles(ANSWER).unwrap();
    assert_eq!(roles.len(), 2);
    let llc = &roles[0];
    assert_eq!(
        (
            llc.account.as_str(),
            llc.auth_service.as_str(),
            llc.level.as_str()
        ),
        ("larimerllc", "auth-multi", "approve")
    );
    // Which of the account's slots that service holds; a row that does
    // not say reads as not said.
    assert_eq!(llc.slot.as_str(), "both");
    assert_eq!(roles[1].slot.as_str(), "");
    assert_eq!(
        (
            llc.public,
            llc.owned,
            llc.via.as_str(),
            llc.deeper,
            llc.waiting,
            llc.ready
        ),
        (false, false, "", true, 2, 1)
    );
    let union = &roles[1];
    assert_eq!(
        (
            union.account.as_str(),
            union.auth_service.as_str(),
            union.level.as_str()
        ),
        ("tradeunion", "union-vote", "propose")
    );
    // Reached THROUGH the first: said, and not as the person's own.
    assert_eq!(
        (
            union.public,
            union.via.as_str(),
            union.deeper,
            union.waiting
        ),
        (true, "larimerllc", false, 0)
    );
}

#[test]
fn a_refusal_and_a_garbled_answer_are_never_no_roles() {
    assert!(read_roles(r#"{"data":{"rolesOf":null},"errors":[{"message":"not authorized: sign in to be answered about yourself"}]}"#)
        .unwrap_err()
        .text()
        .contains("sign in"));
    assert!(read_roles("<html>").is_err());
    assert!(read_roles(r#"{"data":{}}"#).is_err());
    // A row with a level that is not one is not shown as a role.
    assert!(read_roles(&ANSWER.replace(r#""level":"approve""#, r#""level":"owner""#)).is_err());
    assert_eq!(
        read_roles(r#"{"data":{"rolesOf":[]}}"#).unwrap(),
        Vec::new()
    );
}

#[test]
fn only_an_account_name_goes_into_the_query() {
    assert!(roles_query("alice")
        .unwrap()
        .contains(r#"rolesOf(who: "alice")"#));
    for bad in ["", "Alice", "a\") { x }", "a b", "aaaaaaaaaaaaaaaaaaa"] {
        assert!(roles_query(bad).is_err(), "{bad:?} went into a query");
    }
}

// ---------------------------------------------------------------------------
// A SERVICE'S OWN SUB-ACCOUNTS. Installing a package writes rows of ownership
// for a service's sub-accounts (`ex+1`), so the registry answers them to the
// person who owns the service. They are not roles a person acts as, and their
// names are account names: the one-shot call leaves them out, as the live
// answer does (`query::is_sub_account`), and does not refuse the answer.

mod common;

use common::{row, with, Host};
use roles_client_plugin::api::Role;
use serde_json::{json, Value};

/// What the registry answers a person who has a role and owns the service
/// `ex`, which has two sub-accounts.
fn owner_of_a_service(cut: bool) -> Vec<Value> {
    let owned = |name: &str| {
        with(
            row(name, "auth-delg", "approve", "both"),
            json!({"owned": true}),
        )
    };
    vec![
        row("larimerllc", "auth-multi", "approve", "both"),
        with(owned("ex"), json!({"deeper": true})),
        with(owned("ex+1"), json!({"via": "ex"})),
        with(
            owned("ex+2"),
            json!({"via": "ex", "more": if cut { json!(true) } else { Value::Null }}),
        ),
    ]
}

fn answer_of(rows: &[Value]) -> String {
    json!({"data": {"rolesOf": rows}}).to_string()
}

fn accounts(roles: &[Role]) -> Vec<(&str, bool)> {
    roles
        .iter()
        .map(|role| (role.account.as_str(), role.more))
        .collect()
}

#[test]
fn an_answer_with_a_services_sub_accounts_is_read_and_they_are_left_out() {
    // Not cut: the person's role and the service; no row says more.
    let roles = read_roles(&answer_of(&owner_of_a_service(false)))
        .expect("an answer with sub-account rows is an answer");
    assert_eq!(accounts(&roles), [("larimerllc", false), ("ex", false)]);
    let ex = &roles[1];
    assert_eq!(
        (ex.auth_service.as_str(), ex.level.as_str(), ex.owned, ex.deeper),
        ("auth-delg", "approve", true, true)
    );
    // CUT, and the registry said so on a sub-account's row, its last: the
    // last row that is answered says it.
    let roles = read_roles(&answer_of(&owner_of_a_service(true))).unwrap();
    assert_eq!(accounts(&roles), [("larimerllc", false), ("ex", true)]);
    // A name with a `+` that is no sub-account's name is still no account,
    // and a sub-account's row that is not a role is still not one: the
    // answer is refused, never read as fewer roles.
    for bad in ["ex+", "ex+x", "ex+256", "ex+01", "+1", "Ex+1"] {
        let mut rows = owner_of_a_service(false);
        rows[2]["account"] = json!(bad);
        assert!(read_roles(&answer_of(&rows)).is_err(), "{bad:?} was read");
    }
    let mut rows = owner_of_a_service(false);
    rows[2]["level"] = json!("owner");
    assert!(read_roles(&answer_of(&rows)).is_err());
}

#[test]
fn roles_of_answers_the_owner_of_a_service_without_its_sub_accounts() {
    // The one call, as Home's dock makes it, with the node played.
    let mut host = Host::start();
    host.node.rows = owner_of_a_service(true);
    let said: Vec<Role> = psio::from_pssz(
        &host
            .view("roles_of", psio::to_pssz(&("alice".to_string(),)))
            .expect("the owner of a service is answered"),
    )
    .unwrap();
    assert_eq!(accounts(&said), [("larimerllc", false), ("ex", true)]);
    assert_eq!(host.queries.len(), 1);
}
