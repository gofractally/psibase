//! The plugin's read of one invite (src/read.rs), as a plain function: what
//! each thing the host can hand back for the query comes to. And, further
//! down, what the exports that ask about the active invite, or act on it,
//! answer (src/active.rs), with a played token table in the plugin's place.
//! And, in read/token.rs, what a link's text and the device's kept records
//! come to (src/token.rs), with a played device.

#[path = "../src/active.rs"]
mod active;
#[path = "../src/read.rs"]
mod read;
#[path = "../src/token.rs"]
mod token;
#[path = "read/token.rs"]
mod token_tests;

use active::{Invites, Refused};
use read::{invite_of, NotRead};
use serde::Deserialize;

/// What the plugin asks of an invite before an account is made with it.
#[allow(non_snake_case)]
#[derive(Debug, PartialEq, Deserialize)]
struct Current {
    numAccounts: u16,
}

fn read_of(answer: Result<&str, &str>) -> Result<Option<Current>, NotRead> {
    invite_of(answer.map(str::to_string).map_err(str::to_string))
}

fn not_read(why: &str) -> Result<Option<Current>, NotRead> {
    Err(NotRead(why.to_string()))
}

/// THE FAULT: a read of an invite that FAILED taken for "there is no such
/// invite", or stopping the plugin. The host's http plugin says an answer
/// that is not 2xx as a failure, in words; the plugin unwrapped that (it
/// stopped), and before the host looked at the status it parsed the node's
/// refusal, found no invite in it and went on as if the invite did not
/// exist: "no longer valid or expired", for an invite nobody had read. A
/// failed read is a failure in the words it failed with; "no such invite"
/// is only the service's own answer.
#[test]
fn a_read_of_an_invite_that_failed_is_a_failure_in_its_words_and_never_no_invite() {
    // AN ANSWER THAT IS NOT 2xx, as the host's http plugin says it: the
    // words come back as they are.
    for said in [
        r#"the node answered 404: {"error":"no such endpoint"}"#,
        "the node answered 503: the node is starting",
        "the node answered 401",
        // (A query the service refused, and a request that did not go out.)
        r#"Graphql query error: [{"message":"not authorized"}]"#,
        "Http request error: the node did not answer",
    ] {
        assert_eq!(read_of(Err(said)), not_read(said), "{said}");
    }

    // WHAT IS NOT AN ANSWER TO THE QUERY is not "no invite" either: the
    // node's refusal, which is JSON and was handed on under any status
    // before; an answer with no `inviteById`; text that is no JSON.
    let cannot = |why: &str| {
        not_read(&format!(
            "the answer to the invite's query cannot be read: {why}"
        ))
    };
    assert_eq!(
        read_of(Ok(r#"{"error":"no such endpoint"}"#)),
        cannot("it has no `data`")
    );
    assert_eq!(
        read_of(Ok(r#"{"data":{}}"#)),
        cannot("its `data` has no `inviteById`")
    );
    assert_eq!(
        read_of(Ok(r#"{"data":null}"#)),
        cannot("its `data` has no `inviteById`")
    );
    assert!(matches!(
        read_of(Ok("<html>not found</html>")),
        Err(NotRead(why)) if why.starts_with("the answer to the invite's query cannot be read: ")
    ));
    // An invite that is not the shape asked for.
    assert!(matches!(
        read_of(Ok(r#"{"data":{"inviteById":{"numAccounts":"many"}}}"#)),
        Err(NotRead(why)) if why.starts_with("the answer to the invite's query cannot be read: ")
    ));

    // THE SERVICE'S OWN ANSWER: there is no such invite; and the invite.
    assert_eq!(read_of(Ok(r#"{"data":{"inviteById":null}}"#)), Ok(None));
    assert_eq!(
        read_of(Ok(r#"{"data":{"inviteById":{"numAccounts":3}}}"#)),
        Ok(Some(Current { numAccounts: 3 }))
    );
}

// ---------------------------------------------------------------------------
// THE ACTIVE INVITE (src/active.rs): `is-active-invite`, `get-active-invite`,
// `create-new-account`, `accept`.
//
// THE FAULT, in each: while these exports had no `result`, a read of the
// invite that failed could only be `false`, `none`, or a stop of the plugin
// that answered nobody. They have a `result` now. Held here: a failed read is
// the export's error, in its words; what cannot be done is an error too; and
// a call that ends in such an error has done nothing before it.

/// How a call ended that did not go through: a read or a step that failed,
/// in its words, or what the export refused.
#[derive(Debug, PartialEq)]
enum Stopped {
    Failed(&'static str),
    Refused(Refused),
}

impl From<Refused> for Stopped {
    fn from(refused: Refused) -> Self {
        Stopped::Refused(refused)
    }
}

/// A played token table, host and transaction: what each of them answers,
/// and what was done, in order.
struct Played {
    active: Result<Option<u32>, &'static str>,
    can_create: Result<bool, &'static str>,
    credential: Result<(), &'static str>,
    creation: Result<(), &'static str>,
    noting: Result<(), &'static str>,
    done: Vec<String>,
}

/// Invite 7 is active and can create an account; every step goes through.
fn invited() -> Played {
    Played {
        active: Ok(Some(7)),
        can_create: Ok(true),
        credential: Ok(()),
        creation: Ok(()),
        noting: Ok(()),
        done: Vec::new(),
    }
}

/// No invite is active. (Of none, the table says that it cannot create an
/// account.)
fn uninvited() -> Played {
    Played {
        active: Ok(None),
        can_create: Ok(false),
        ..invited()
    }
}

impl Invites for Played {
    type Failed = Stopped;

    fn active_id(&mut self) -> Result<Option<u32>, Stopped> {
        self.active.map_err(Stopped::Failed)
    }

    fn can_create(&mut self) -> Result<bool, Stopped> {
        self.can_create.map_err(Stopped::Failed)
    }

    fn is_account_name(&self, account: &str) -> bool {
        // (The played rule: a name has no capital letter.)
        !account.chars().any(char::is_uppercase)
    }

    fn use_credential(&mut self) -> Result<(), Stopped> {
        self.credential.map_err(Stopped::Failed)?;
        self.done.push("the credential is used".to_string());
        Ok(())
    }

    fn add_creation(&mut self, account: &str) -> Result<String, Stopped> {
        self.creation.map_err(Stopped::Failed)?;
        self.done.push(format!("{account} is created"));
        Ok(format!("the key of {account}"))
    }

    fn note_created(&mut self) -> Result<(), Stopped> {
        self.noting.map_err(Stopped::Failed)?;
        self.done.push("noted: an account was created".to_string());
        Ok(())
    }

    fn add_acceptance(&mut self, id: u32) {
        self.done.push(format!("invite {id} is accepted"));
    }

    fn note_accepted(&mut self) -> Result<(), Stopped> {
        self.noting.map_err(Stopped::Failed)?;
        self.done.push("noted: the invite was accepted".to_string());
        Ok(())
    }
}

/// The words a read failed with, as the plugin's own error says them.
const DOWN: &str = "Graphql error: the node answered 503: the node is starting";

fn failed<T>() -> Result<T, Stopped> {
    Err(Stopped::Failed(DOWN))
}

fn refused<T>(why: Refused) -> Result<T, Stopped> {
    Err(Stopped::Refused(why))
}

fn steps(done: &[&str]) -> Vec<String> {
    done.iter().map(|step| step.to_string()).collect()
}

/// What `create-new-account` answered, and what had been done when it did.
fn create(mut played: Played, account: &str) -> (Result<String, Stopped>, Vec<String>) {
    let answer = active::create_new_account(&mut played, account);
    (answer, played.done)
}

/// What `accept` answered, and what had been done when it did.
fn accept(mut played: Played) -> (Result<(), Stopped>, Vec<String>) {
    let answer = active::accept(&mut played);
    (answer, played.done)
}

#[test]
fn is_active_invite_says_whether_there_is_an_invite() {
    assert_eq!(
        [
            active::is_active(&mut invited()),
            active::is_active(&mut uninvited())
        ],
        [Ok(true), Ok(false)]
    );
}

#[test]
fn is_active_invite_answers_a_failed_read_as_its_error_and_never_as_false() {
    let mut unread = Played {
        active: Err(DOWN),
        ..invited()
    };
    assert_eq!(active::is_active(&mut unread), failed());
}

#[test]
fn get_active_invite_is_none_only_where_there_is_no_invite() {
    assert_eq!(active::active_invite(&mut uninvited()), Ok(None));
}

#[test]
fn get_active_invite_says_whether_the_invite_can_create_an_account() {
    let mut used_up = Played {
        can_create: Ok(false),
        ..invited()
    };
    assert_eq!(
        [
            active::active_invite(&mut invited()),
            active::active_invite(&mut used_up)
        ],
        [Ok(Some(true)), Ok(Some(false))]
    );
}

#[test]
fn get_active_invite_answers_a_failed_read_of_the_invite_as_its_error_and_never_as_none() {
    let mut unread = Played {
        active: Err(DOWN),
        ..invited()
    };
    assert_eq!(active::active_invite(&mut unread), failed());
}

#[test]
fn get_active_invite_answers_a_failed_read_of_what_is_left_as_its_error_and_never_as_cannot() {
    let mut unread = Played {
        can_create: Err(DOWN),
        ..invited()
    };
    assert_eq!(active::active_invite(&mut unread), failed());
}

#[test]
fn create_new_account_uses_the_credential_adds_the_creation_and_notes_it_in_that_order() {
    assert_eq!(
        create(invited(), "alice1"),
        (
            Ok("the key of alice1".to_string()),
            steps(&[
                "the credential is used",
                "alice1 is created",
                "noted: an account was created"
            ])
        )
    );
}

#[test]
fn create_new_account_refuses_what_is_no_account_name_before_anything_is_done() {
    assert_eq!(
        create(invited(), "Alice1"),
        (refused(Refused::InvalidAccountName), steps(&[]))
    );
}

#[test]
fn create_new_account_says_that_there_is_no_invite_before_anything_is_done() {
    assert_eq!(
        create(uninvited(), "alice1"),
        (refused(Refused::NoActiveInvite), steps(&[]))
    );
}

#[test]
fn create_new_account_refuses_an_invite_that_cannot_create_one_before_anything_is_done() {
    let used_up = Played {
        can_create: Ok(false),
        ..invited()
    };
    assert_eq!(
        create(used_up, "alice1"),
        (refused(Refused::CannotCreateAccount), steps(&[]))
    );
}

#[test]
fn create_new_account_answers_a_failed_read_of_the_invite_as_its_error_with_nothing_done() {
    let unread = Played {
        active: Err(DOWN),
        ..invited()
    };
    assert_eq!(create(unread, "alice1"), (failed(), steps(&[])));
}

#[test]
fn create_new_account_answers_a_failed_read_of_what_is_left_as_its_error_with_nothing_done() {
    let unread = Played {
        can_create: Err(DOWN),
        ..invited()
    };
    assert_eq!(create(unread, "alice1"), (failed(), steps(&[])));
}

#[test]
fn create_new_account_adds_no_creation_where_the_credential_could_not_be_used() {
    let no_credential = Played {
        credential: Err(DOWN),
        ..invited()
    };
    assert_eq!(create(no_credential, "alice1"), (failed(), steps(&[])));
}

#[test]
fn create_new_account_notes_nothing_where_the_creation_could_not_be_added() {
    let no_key = Played {
        creation: Err(DOWN),
        ..invited()
    };
    assert_eq!(
        create(no_key, "alice1"),
        (failed(), steps(&["the credential is used"]))
    );
}

#[test]
fn create_new_account_answers_a_note_that_failed_as_its_error() {
    let no_note = Played {
        noting: Err(DOWN),
        ..invited()
    };
    assert_eq!(create(no_note, "alice1").0, failed());
}

#[test]
fn accept_uses_the_credential_adds_the_acceptance_and_notes_it_in_that_order() {
    assert_eq!(
        accept(invited()),
        (
            Ok(()),
            steps(&[
                "the credential is used",
                "invite 7 is accepted",
                "noted: the invite was accepted"
            ])
        )
    );
}

#[test]
fn accept_says_that_there_is_no_invite_and_does_nothing() {
    assert_eq!(
        accept(uninvited()),
        (refused(Refused::NoActiveInvite), steps(&[]))
    );
}

#[test]
fn accept_answers_a_failed_read_of_the_invite_as_its_error_with_nothing_done() {
    let unread = Played {
        active: Err(DOWN),
        ..invited()
    };
    assert_eq!(accept(unread), (failed(), steps(&[])));
}

#[test]
fn accept_adds_no_acceptance_where_the_credential_could_not_be_used() {
    let no_credential = Played {
        credential: Err(DOWN),
        ..invited()
    };
    assert_eq!(accept(no_credential), (failed(), steps(&[])));
}

#[test]
fn accept_answers_a_note_that_failed_as_its_error() {
    let no_note = Played {
        noting: Err(DOWN),
        ..invited()
    };
    assert_eq!(accept(no_note).0, failed());
}
