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
