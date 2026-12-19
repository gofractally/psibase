//! The client plugin's query text and its reading of the answers. Each
//! test names the fault it is there to catch.

use union_vote_client_plugin::{is_account, read_union, read_unions, union_query, unions_query};

const ANSWER: &str = r#"{"data":{"union":{"account":"tradeunion","totalVotes":"60","needed":"31","period":259200,
"members":[{"account":"larimerllc","votes":12},{"account":"dave","votes":20},{"account":"erin","votes":16}]},
"motionsOf":[{"id":"2","title":"Pay 500 to printer","proposer":"larimerllc","state":"open","passed":false,
"yes":"12","no":"16","total":"60","needed":"31","closes":"2026-12-17T09:48:00Z","secondsLeft":1000,
"votes":[{"member":"larimerllc","yes":true},{"member":"erin","yes":false}]}]}}"#;

// FAULT: a name that is not an account's is put into the query text
// (a quote ends the string and the rest is read as query).
#[test]
fn only_an_account_name_goes_into_a_query() {
    assert!(is_account("tradeunion"));
    for bad in [
        "",
        "trade\" union",
        "Trade",
        "a}b",
        "abcdefghijklmnopqrstuvwxy",
    ] {
        assert!(!is_account(bad), "{bad:?}");
        assert!(union_query(bad).is_err(), "{bad:?}");
        assert!(unions_query(bad).is_err(), "{bad:?}");
    }
    assert!(union_query("tradeunion")
        .unwrap()
        .contains(r#"union(account: "tradeunion")"#));
}

// FAULT: the reader's own vote is taken from another member's, its
// votes held from another row, or numbers written as text are dropped.
#[test]
fn a_union_is_read_as_its_reader_sees_it() {
    let erin = read_union("tradeunion", "erin", ANSWER).unwrap();
    assert!(erin.found);
    assert_eq!((erin.total, erin.needed, erin.period), (60, 31, 259_200));
    assert_eq!(erin.yours, 16);
    assert_eq!(erin.members.len(), 3);
    let motion = &erin.motions[0];
    assert_eq!((motion.id, motion.yes, motion.no), (2, 12, 16));
    assert_eq!(motion.voted, "no");
    assert_eq!(
        read_union("tradeunion", "larimerllc", ANSWER)
            .unwrap()
            .motions[0]
            .voted,
        "yes"
    );
    let dave = read_union("tradeunion", "dave", ANSWER).unwrap();
    assert_eq!((dave.yours, dave.motions[0].voted.as_str()), (20, ""));
    let nobody = read_union("tradeunion", "", ANSWER).unwrap();
    assert_eq!((nobody.yours, nobody.motions[0].voted.as_str()), (0, ""));
}

// FAULT: an account with no union reads as an empty union; an answer
// about another account is shown under the name that was asked; a
// refusal is shown as "no union".
#[test]
fn what_is_not_a_union_is_said_so() {
    let none = read_union(
        "alice",
        "alice",
        r#"{"data":{"union":null,"motionsOf":[]}}"#,
    )
    .unwrap();
    assert!(!none.found);
    assert!(read_union("otherunion", "erin", ANSWER).is_err());
    let refused = read_union(
        "tradeunion",
        "erin",
        r#"{"errors":[{"message":"not now"}]}"#,
    );
    assert!(refused.unwrap_err().text().contains("not now"));
    assert!(read_union("tradeunion", "erin", "<html>").is_err());
}

#[test]
fn the_names_of_a_members_unions_are_read() {
    let names =
        read_unions(r#"{"data":{"unionsOf":[{"account":"tradeunion"},{"account":"guild"}]}}"#);
    assert_eq!(names.unwrap(), vec!["tradeunion", "guild"]);
    assert!(read_unions(r#"{"data":{}}"#).is_err());
}
