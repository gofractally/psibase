//! What needs no node: this service's copy of the answer the chain's
//! transaction service gives about a request's session (`SessionInfo`),
//! held to the bytes that service packs. Built for the machine it runs
//! on. (What the service does on a node is the chain tests': `tests.rs`.)

use crate::SessionInfo;
use psibase::account;

// The answer to three requests, packed. THE SAME THREE STRINGS are in
// packages/system/Transact/test/Transact-test.cpp ("The lookup's answer is
// packed as the bytes the Rust copy of it is held to"), where the
// transaction service's own answers are held to them.

/// alice by a token made for the app `get-user`, with the visitor's
/// cookie of the same token.
const ALICE_AT_AN_APP: &str = "15000000150000001d0000001d0000002200000001220000\
                               0000000000008f1709616c6963650000009149d7fe54";
/// Nobody.
const NOBODY: &str = "110000001100000011000000110000001100000000";
/// alice by her own token: its app is `transact`.
const ALICE_BY_HER_OWN: &str = "15000000150000001d0000001d0000001d000000011d0000\
                                0000000000008f1709000000b8f5f1d21f";

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0);
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What the copy reads of an answer, and the bytes it packs that as.
fn read(answer: &str) -> (SessionInfo, String) {
    let session: SessionInfo = psio::from_pssz(&unhex(answer)).expect("the copy reads the answer");
    let packed = hex(&psio::to_pssz(&session));
    (session, packed)
}

/// THE COPY HAS EVERY MEMBER OF THE ANSWER, EACH IN ITS PLACE. A reader
/// takes a record that has members at its end which the reader does not
/// declare, and drops them: a copy that is behind the declaration reads
/// on and says nothing. So the copy is held to bytes: what it reads of
/// an answer it packs as the same bytes. The members are named, each
/// with what the request was: none of them has moved.
///
/// Before the copy had the app: the first and the third answer were
/// packed without their last member.
/// FAULT: the copy declares `app` before `bearer`, not last.
#[test]
fn the_copy_of_the_lookups_answer_has_every_member_in_its_place() {
    let (session, packed) = read(ALICE_AT_AN_APP);
    assert_eq!(session.user, Some(account!("alice")));
    assert_eq!(session.guest, "");
    assert_eq!(session.visitor, "alice");
    assert_eq!(session.anon, "");
    assert!(session.bearer);
    assert_eq!(session.app, Some(account!("get-user")));
    assert_eq!(packed, ALICE_AT_AN_APP, "alice at an app");

    let (session, packed) = read(NOBODY);
    assert_eq!(session.user, None);
    assert_eq!(session.guest, "");
    assert_eq!(session.visitor, "");
    assert_eq!(session.anon, "");
    assert!(!session.bearer);
    assert_eq!(session.app, None);
    assert_eq!(packed, NOBODY, "nobody");

    let (session, packed) = read(ALICE_BY_HER_OWN);
    assert_eq!(session.user, Some(account!("alice")));
    assert_eq!(session.guest, "");
    assert_eq!(session.visitor, "");
    assert_eq!(session.anon, "");
    assert!(session.bearer);
    assert_eq!(session.app, Some(account!("transact")));
    assert_eq!(packed, ALICE_BY_HER_OWN, "alice by her own token");
}
