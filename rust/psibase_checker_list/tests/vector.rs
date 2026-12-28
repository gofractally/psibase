//! The reader is held to the file every reader of `GET /common/checkers`
//! is held to, doc/consensus/vectors/checkers.json: the file itself, read
//! here, and no copy of its cases.
//!
//! This crate has no dependencies, a test's included, so the file is read
//! by its lines: it is written one member to a line (`"name": "..."`,
//! `"packed": "..."`, `"outcome": "..."`, and for an accepted case each
//! entry's `"account": "..."` and `"codeHash": "..."`). A file that is not
//! written so reads as too few cases, and the first test says so.

use psibase_checker_list::{of_bytes, Entry, NotCheckers, ENTRY_BYTES};

const FILE: &str = include_str!("../../../doc/consensus/vectors/checkers.json");

#[derive(Debug, Default)]
struct Case {
    name: String,
    packed: Vec<u8>,
    outcome: String,
    entries: Vec<Entry>,
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(
        text.len() % 2 == 0 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "{text}"
    );
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

/// The text of the member `name` on `line`, if the line is that member.
fn member<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let rest = line.trim().strip_prefix(&format!("\"{name}\": \""))?;
    let rest = rest.strip_suffix(',').unwrap_or(rest);
    rest.strip_suffix('"')
}

fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    let mut account = None;
    for line in FILE.lines() {
        if let Some(name) = member(line, "name") {
            cases.push(Case {
                name: name.to_string(),
                ..Case::default()
            });
            account = None;
        }
        let Some(case) = cases.last_mut() else {
            continue;
        };
        if let Some(packed) = member(line, "packed") {
            case.packed = unhex(packed);
        }
        if let Some(outcome) = member(line, "outcome") {
            case.outcome = outcome.to_string();
        }
        if let Some(number) = member(line, "account") {
            account = Some(number.parse::<u64>().expect("an account's number"));
        }
        if let Some(code_hash) = member(line, "codeHash") {
            case.entries.push(Entry {
                account: account.take().expect("an entry's account before its hash"),
                code_hash: unhex(code_hash).try_into().expect("a hash of 32 bytes"),
            });
        }
    }
    cases
}

/// THE FAULT THIS CATCHES: a reader that takes an answer the file says is
/// refused (a size that is no multiple of 40, a hash of 32 zero bytes, an
/// account twice), refuses one it says is accepted (a hash whose first
/// eight bytes are zero among them), or says other entries or another
/// order than the file's.
#[test]
fn the_reader_takes_and_refuses_what_the_vector_says() {
    let (mut accepted, mut refused, mut begins_with_zero) = (0, 0, 0);
    for case in cases() {
        let read = of_bytes(&case.packed);
        match case.outcome.as_str() {
            "accepted" => {
                assert_eq!(read.as_deref(), Ok(&case.entries[..]), "{}", case.name);
                // (What the file says the answer says is as long as the answer.)
                assert_eq!(
                    case.entries.len() * ENTRY_BYTES,
                    case.packed.len(),
                    "{}",
                    case.name
                );
                begins_with_zero += case
                    .entries
                    .iter()
                    .filter(|entry| entry.code_hash[..8] == [0; 8])
                    .count();
                accepted += 1;
            }
            "refused" => {
                assert!(read.is_err(), "{}: taken as {read:?}", case.name);
                assert!(case.entries.is_empty(), "{}", case.name);
                refused += 1;
            }
            outcome => panic!("{}: outcome `{outcome}`", case.name),
        }
    }
    // Both kinds were there: the file was read, and not an empty one.
    assert!(
        accepted >= 6 && refused >= 6,
        "{accepted} accepted, {refused} refused"
    );
    // (the case that a reader of a hash's first bytes alone would refuse)
    assert!(
        begins_with_zero >= 1,
        "no accepted entry's hash begins with eight zero bytes"
    );
}

/// The bytes of the accepted case of the file whose name starts so.
fn packed_case(name: &str) -> Vec<u8> {
    let case = cases()
        .into_iter()
        .find(|case| case.name.starts_with(name))
        .unwrap_or_else(|| panic!("the vector has no case `{name}`"));
    assert_eq!(case.outcome, "accepted");
    case.packed
}

/// BESIDE THE FILE. Its two cases of an account listed twice have the two
/// entries next to each other: a reader that compared each entry with the
/// one before it would pass them. Here they are apart. And each of the
/// three refusals says which it is, with the account it is about.
///
/// THE FAULT THIS CATCHES: an account listed twice taken where its entries
/// are apart; a refusal that names another reason or another account.
#[test]
fn an_account_listed_twice_is_refused_wherever_its_entries_are() {
    let three = packed_case("the default checker of each key type");
    let first = of_bytes(&three).unwrap()[0];
    let second = of_bytes(&three).unwrap()[1];
    // The three entries, then the first again.
    let apart = [&three[..], &three[..ENTRY_BYTES]].concat();
    assert_eq!(
        of_bytes(&apart),
        Err(NotCheckers::Twice {
            account: first.account
        })
    );
    assert_eq!(
        of_bytes(&apart[..119]),
        Err(NotCheckers::Size { bytes: 119 })
    );
    // The hash of the LAST entry is zero (the file's is in the middle).
    let mut no_code = three[..2 * ENTRY_BYTES].to_vec();
    no_code[ENTRY_BYTES + 8..].fill(0);
    assert_eq!(
        of_bytes(&no_code),
        Err(NotCheckers::NoCode {
            account: second.account
        })
    );
    // All 32 bytes are asked: with one byte of the hash left, the last of
    // them, the entry names code and the list is taken.
    *no_code.last_mut().unwrap() = 1;
    assert_eq!(of_bytes(&no_code).map(|list| list.len()), Ok(2));
    no_code[ENTRY_BYTES + 8..].fill(0);
    assert_eq!(
        of_bytes(&no_code),
        Err(NotCheckers::NoCode {
            account: second.account
        })
    );
}

/// THE FAULT THIS CATCHES: a refusal worded otherwise by one reader than
/// by another, or one that writes an account otherwise than its caller
/// writes accounts. The words are these, whoever says them; the account is
/// what the caller's `name` gives for its number.
#[test]
fn a_refusal_is_said_in_the_same_words_by_whoever_says_it() {
    let name = |number: u64| format!("<{number}>");
    assert_eq!(
        NotCheckers::Size { bytes: 47 }.words(name),
        "its 47 bytes are no whole number of 40-byte entries"
    );
    assert_eq!(
        NotCheckers::NoCode { account: 7 }.words(name),
        "the hash it gives `<7>` is 32 zero bytes, which name no code"
    );
    assert_eq!(
        NotCheckers::Twice { account: 9 }.words(name),
        "it lists `<9>` twice"
    );
}
