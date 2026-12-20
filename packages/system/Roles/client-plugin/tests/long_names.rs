//! LONG NAMES (gofractally/psibase#2608, #2718 item 8): a name whose code
//! does not fit its account's number is HASHED, and the text of the number
//! (`#` and 13 characters) is no name. What the live picture knows an
//! account by is its NUMBER (`picture::account`, the name read exactly):
//! the person signed in by such a name is told of their own rows, and of
//! nobody else's, and a row the registry says as the text of a number is a
//! role like any other.

mod common;

use common::{account, row, set, Host, Prepared, ROLES};
use roles_client_plugin::picture;

/// A short name that is hashed, and two of 24 characters.
const HASHED: &str = "tkbznonku";
const TEAM: &str = "our-team-of-2026-treasur";
const OTHER: &str = "abcdefghijklmnopqrstuvwx";

#[test]
fn a_name_and_the_text_of_its_number_are_one_account() {
    for name in [HASHED, TEAM, OTHER] {
        // (`#` and 13 characters: no name.)
        let text = account(name).to_string();
        assert_eq!(picture::account(name), Some(account(name)), "{name}");
        assert_eq!(picture::account(&text), Some(account(name)), "{text}");
    }
}

#[test]
fn a_person_whose_number_does_not_give_the_name_back_is_told_of_their_own_rows_and_of_nobody_elses()
{
    let mut host = Host::start_as(HASHED);
    host.node.rows = vec![row("larimerllc", "auth-multi", "approve")];
    let roles = Prepared::new(ROLES);
    let page = host.watch(&roles);
    host.item(page);
    // A team whose own name is long takes them in, in block 45. The registry's event
    // names the person BY NUMBER, and its answer says the team as the text of its number.
    let now = vec![
        row("larimerllc", "auth-multi", "approve"),
        row(&account(TEAM).to_string(), "auth-multi", "propose"),
    ];
    host.node_has(45, now);
    host.block(45, vec![set(HASHED, TEAM, "auth-multi")]);
    // ONE read, asked as the person, and one new answer with the row in it.
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);
    assert!(
        host.reads[0]
            .query
            .contains(&format!(r#"rolesOf(who: "{HASHED}")"#)),
        "{}",
        host.reads[0].query
    );
    let item = host.item(page);
    assert_eq!(roles.failure(&item.answer), None);
    // (Both rows, each known by its account's number: whichever text says the account.)
    let rows = roles.rows(&item.answer);
    let accounts: Vec<_> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|row| picture::account(row["account"].as_str().unwrap()))
        .collect();
    assert_eq!(accounts, [Some(account("larimerllc")), Some(account(TEAM))]);
    // An event that names another person with such a name is not theirs: nothing is read.
    host.block(46, vec![set(OTHER, "bobs-club", "auth-multi")]);
    assert_eq!((host.reads.len(), host.items(page).len()), (1, 0));
}
