//! A RECOVERY PARTNER'S TWO LISTS HELD TO AUTH-SIG'S OWN VECTOR
//! (gofractally/psibase#3275).
//!
//! `recovery` of `../test/vectors/record-pql.json` is a chain of its own:
//! the accounts it stores (`records`), and for each of the two lists the
//! text of its query and whole reads of it (`cases`), each page after page
//! (`pages`: the request and the whole body of the answer, written by the
//! query service's own test from the running service). This crate must ask
//! every page with the request the file has, stop where the file's pages
//! stop, and read what they list as the file's plain members say. Neither
//! side is bent to the other here: a page the reader does not read as the
//! file says is a finding about one of them.
//!
//! A LIST ASKED BY ANYBODY BUT THE PARTNER (`refused` of a list: by the
//! session of another account, and with no session) is not told, and the
//! service's refusal is an answer: the list's field is null in it and is
//! named as the field that failed, in the service's own words. This crate
//! must read it as that (`failed` of the case: where, and the words), never
//! as a list and never as bytes that are no answer.
//!
//! A CASE WITHOUT ITS BYTES (`pages`, or `answer` of a refused one) HAS NOT
//! BEEN RUN YET, and its test fails on it in those words: nothing is held
//! to bytes that are not there.

mod common;

use auth_sig_record::{first_page, List, Listed, Listing, NotRecord, RecoveryRequest, State};
use common::{file, hex, key_of, member, name, number, record_of, text, time_of, u32_of, unhex};
use serde_json::Value;

fn recovery() -> Value {
    member(&file(), "recovery").clone()
}

/// The part of the file that is of `list`: its query and its cases.
fn part(list: List) -> Value {
    member(&recovery(), "lists")
        .as_array()
        .expect("`lists`")
        .iter()
        .find(|part| part["field"] == list.field())
        .unwrap_or_else(|| panic!("the file has no list `{}`", list.field()))
        .clone()
}

/// The accounts the file stores, each as a list has it: the record and the
/// sets of new keys, from their plain members.
fn stored() -> Vec<Listed> {
    member(&recovery(), "records")
        .as_array()
        .expect("`records`")
        .iter()
        .map(|held| Listed {
            record: record_of(held).expect("an account of `records` has a record"),
            recovery_requests: member(held, "recoveryRequests")
                .as_array()
                .expect("`recoveryRequests`")
                .iter()
                .map(|asked| RecoveryRequest {
                    id: u32_of(member(asked, "id")),
                    owner: key_of(member(asked, "owner")),
                    active: key_of(member(asked, "active")),
                    time: time_of(text(asked, "time")),
                })
                .collect(),
        })
        .collect()
}

/// THE FAULT THIS CATCHES: a list asked with another query than the one
/// the service's own test asks and writes the pages of, or the two lists
/// taken for each other.
#[test]
fn the_two_lists_are_asked_with_the_texts_the_vector_has() {
    assert_eq!(
        member(&recovery(), "lists")
            .as_array()
            .expect("`lists`")
            .len(),
        List::ALL.len()
    );
    for list in List::ALL {
        assert_eq!(list.query(), text(&part(list), "query"));
    }
    assert_ne!(List::Accounts.query(), List::Waiting.query());
}

/// THE FAULTS THIS CATCHES: a page's request that is not, byte for byte,
/// the one the service's own test sent (the partner, the size of a page or
/// the place to start after in another form or order; a place given with
/// the first page; another place than the one the page before ended at); a
/// reader that stops before the list ends or asks on after it; and one
/// that reads what a page lists otherwise than the file's plain members
/// say (an account skipped or out of its order, a member of the record or
/// of a set of new keys lost or swapped).
#[test]
fn a_partners_lists_are_asked_and_read_page_after_page_as_auth_sigs_own_vector_has_them() {
    let stored = stored();
    let mut read: Vec<(List, usize, Vec<Listed>)> = Vec::new();
    for list in List::ALL {
        let part = part(list);
        let cases = member(&part, "cases").as_array().expect("`cases`");
        assert_eq!(cases.len(), 3, "the cases of {}", list.field());
        for case in cases {
            let said = text(case, "name");
            let pages = case
                .get("pages")
                .unwrap_or_else(|| {
                    panic!(
                        "{}, `{said}`: the case has no `pages`: the service's own test has not \
                         written them yet",
                        list.field()
                    )
                })
                .as_array()
                .expect("`pages`");
            let first = i32::try_from(member(case, "first").as_i64().expect("`first`")).unwrap();
            let mut page = first_page(list, number(text(case, "partner")), first);
            let mut asked = 0;
            let listed = loop {
                let written = pages.get(asked).unwrap_or_else(|| {
                    panic!("`{said}`: the reader asks on after the file's {asked} pages")
                });
                assert_eq!(
                    hex(page.request()),
                    text(written, "request"),
                    "the request of page {asked} of: {said}"
                );
                asked += 1;
                match page.answered(&unhex(text(written, "answer"))) {
                    Ok(Listing::More(next)) => page = next,
                    Ok(Listing::Whole(listed)) => break listed,
                    Err(why) => panic!("page {asked} of `{said}`: {}", why.words(name)),
                }
            };
            assert_eq!(asked, pages.len(), "the pages read of: {said}");
            let names: Vec<String> = listed.iter().map(|l| name(l.record.account)).collect();
            let accounts: Vec<&str> = member(case, "accounts")
                .as_array()
                .expect("`accounts`")
                .iter()
                .map(|account| account.as_str().expect("a name"))
                .collect();
            assert_eq!(names, accounts, "the accounts of: {said}");
            for account in &listed {
                let held = stored
                    .iter()
                    .find(|s| s.record.account == account.record.account);
                assert_eq!(
                    Some(account),
                    held,
                    "{} of: {said}",
                    name(account.record.account)
                );
            }
            read.push((list, asked, listed));
        }
    }
    // What the cases are there for is in what was read: of each list, one
    // read of more than one page and one of no account; a frozen account
    // with two sets of new keys whose ids are not in a row and whose ids
    // of the checking code differ; and an account that waits for nobody,
    // in one list and not in the other.
    for list in List::ALL {
        let of_list = || read.iter().filter(move |(of, ..)| *of == list);
        assert!(of_list().any(|(_, pages, _)| *pages > 1));
        assert!(of_list().any(|(.., listed)| listed.is_empty()));
    }
    let longest = |list: List| {
        read.iter()
            .filter(|(of, ..)| *of == list)
            .map(|(.., listed)| listed)
            .max_by_key(|listed| listed.len())
            .unwrap()
    };
    let (accounts, waiting) = (longest(List::Accounts), longest(List::Waiting));
    let frozen: Vec<_> = accounts
        .iter()
        .filter(|l| l.record.state == State::Frozen)
        .collect();
    assert_eq!(frozen.len(), 1);
    let sets = &frozen[0].recovery_requests;
    assert_eq!(sets.iter().map(|s| s.id).collect::<Vec<_>>(), [1, 3]);
    assert_ne!(sets[0].owner.checker, sets[1].owner.checker);
    assert!(sets.iter().all(|s| s.owner.key != s.active.key));
    assert!(waiting.contains(frozen[0]));
    let normal: Vec<_> = accounts
        .iter()
        .filter(|l| l.record.state == State::Normal)
        .collect();
    assert_eq!(normal.len(), 1);
    assert!(normal[0].recovery_requests.is_empty());
    assert!(!waiting.contains(normal[0]));
    assert_eq!(accounts.len(), waiting.len() + 1);
}

/// THE FAULTS THIS CATCHES: a list the service refuses to who is not its
/// partner read as a list (of no account, or of any), as bytes that are no
/// answer, or as a refusal a caller cannot tell from the others. What the
/// service answers anybody but the partner names the list's field as the
/// one that failed, in words that begin `permission denied`: the reader
/// hands on that field and those words, and says of them that who asks may
/// not be told. And: a request that is not the one the partner's own
/// session posts (who asks is not in a request).
#[test]
fn a_list_refused_to_who_is_not_its_partner_is_read_as_the_field_that_failed() {
    for list in List::ALL {
        let part = part(list);
        let refused = member(&part, "refused").as_array().expect("`refused`");
        // By the session of another account, and with no session.
        assert_eq!(refused.len(), 2, "the refused cases of {}", list.field());
        let mut by_nobody = 0;
        for case in refused {
            let said = text(case, "name");
            let partner = text(case, "partner");
            match member(case, "asker").as_str() {
                Some(asker) => assert_ne!(asker, partner, "{said}"),
                None => {
                    assert!(member(case, "asker").is_null(), "{said}");
                    by_nobody += 1;
                }
            }
            let first = i32::try_from(member(case, "first").as_i64().expect("`first`")).unwrap();
            let page = first_page(list, number(partner), first);
            assert_eq!(
                hex(page.request()),
                text(case, "request"),
                "the request of: {said}"
            );

            let answer = case.get("answer").unwrap_or_else(|| {
                panic!(
                    "{}, `{said}`: the case has no `answer`: the service's own test has not \
                     written it yet",
                    list.field()
                )
            });
            let answer = unhex(answer.as_str().expect("`answer`"));
            let why = match page.answered(&answer) {
                Err(why) => why,
                Ok(Listing::More(_)) => panic!("`{said}` was read as a page of a list"),
                Ok(Listing::Whole(listed)) => {
                    panic!("`{said}` was read as a list of {} accounts", listed.len())
                }
            };
            let failed = member(case, "failed");
            assert_eq!(
                why,
                NotRecord::Failed {
                    at: text(failed, "at").to_string(),
                    why: text(failed, "message").to_string(),
                },
                "{said}"
            );
            assert_eq!(text(failed, "at"), list.field(), "{said}");
            assert_eq!(why.reason(), Some(text(failed, "message")), "{said}");
            assert!(why.permission_denied(), "{said}");
        }
        assert_eq!(by_nobody, 1, "{}", list.field());
    }
}
