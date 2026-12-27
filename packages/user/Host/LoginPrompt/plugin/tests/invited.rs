//! The login prompt and the active invite (src/invited.rs): what
//! `can-create-account`, `create-account`, `connect-account` and
//! `accept-invite` answer, with a played host in the plugin's place.
//!
//! THE FAULTS: a read of the invite that FAILED read as "no account can be
//! created here" (the invite plugin could say a failure only by stopping, and
//! two of the exports had no `result` to hand one on with); a log-in that
//! failed dropped, the call answering as after a log-in; and THE SIGN-IN AND
//! THE INVITE IN ONE CALL: a read of the invite that failed, or an acceptance
//! that failed, failed a call whose log-in stood (what a call wrote outside
//! its transaction is kept where the call fails), so its caller said "not
//! signed in" to a person who was.

#[path = "../src/invited.rs"]
mod invited;

use invited::Prompt;

/// A played host, auth plugin and invite plugin: what each of them answers,
/// and what was asked and done, in order.
struct Played {
    logged_in: bool,
    invite: Result<Option<bool>, &'static str>,
    creating: Result<(), &'static str>,
    logging_in: Result<(), &'static str>,
    accepting: Result<(), &'static str>,
    done: Vec<String>,
}

/// Nobody is logged in; `invite` is what the invite plugin answers; every
/// step goes through.
fn arriving(invite: Result<Option<bool>, &'static str>) -> Played {
    Played {
        logged_in: false,
        invite,
        creating: Ok(()),
        logging_in: Ok(()),
        accepting: Ok(()),
        done: Vec::new(),
    }
}

impl Prompt for Played {
    type Failed = &'static str;

    fn is_logged_in(&mut self) -> bool {
        self.logged_in
    }

    fn active_invite(&mut self) -> Result<Option<bool>, &'static str> {
        self.done.push("the invite is asked for".to_string());
        self.invite
    }

    fn create_as_user(&mut self, name: &str) -> Result<String, &'static str> {
        self.creating?;
        self.done
            .push(format!("{name} is created by the account logged in"));
        Ok(format!("the key of {name}"))
    }

    fn create_with_invite(&mut self, name: &str) -> Result<String, &'static str> {
        self.creating?;
        self.done.push(format!("{name} is created with the invite"));
        Ok(format!("the key of {name}"))
    }

    fn cannot_create(&mut self) -> &'static str {
        "Cannot create account"
    }

    fn connect(&mut self, account: &str) {
        self.done.push(format!("{account} is connected"));
    }

    fn log_in(&mut self, account: &str) -> Result<(), &'static str> {
        self.logging_in?;
        self.done.push(format!("{account} is logged in"));
        Ok(())
    }

    fn disconnect(&mut self, account: &str) {
        self.done
            .push(format!("the connection of {account} is taken back"));
    }

    fn nobody_to_accept(&mut self) -> &'static str {
        NOBODY
    }

    fn accept_invite(&mut self) -> Result<(), &'static str> {
        self.accepting?;
        self.done.push("the invite is accepted".to_string());
        Ok(())
    }
}

/// The words a read of the invite failed with, as the invite plugin says them.
const DOWN: &str = "Graphql error: the node answered 503: the node is starting";
/// The words a log-in failed with.
const NO_LOGIN: &str = "Account not found: alice1";
/// The plugin's own words where there is an invite and nobody to accept it.
const NOBODY: &str = "Nobody is logged in to accept the invite";

fn steps(done: &[&str]) -> Vec<String> {
    done.iter().map(|step| step.to_string()).collect()
}

/// What `create-account` answered, and what had been asked and done.
fn create(mut played: Played) -> (Result<String, &'static str>, Vec<String>) {
    let answer = invited::create_account(&mut played, "alice1");
    (answer, played.done)
}

/// What `connect-account` answered, and what had been asked and done.
fn connect(mut played: Played) -> (Result<(), &'static str>, Vec<String>) {
    let answer = invited::connect_account(&mut played, "alice1");
    (answer, played.done)
}

/// Somebody is logged in to the app; `invite` is what the invite plugin
/// answers; every step goes through.
fn logged_in(invite: Result<Option<bool>, &'static str>) -> Played {
    Played {
        logged_in: true,
        ..arriving(invite)
    }
}

/// What `accept-invite` answered, and what had been asked and done.
fn accept(mut played: Played) -> (Result<(), &'static str>, Vec<String>) {
    let answer = invited::accept_invite(&mut played);
    (answer, played.done)
}

#[test]
fn an_account_that_is_logged_in_can_create_one_whatever_the_invite() {
    let mut logged_in = Played {
        logged_in: true,
        ..arriving(Err(DOWN))
    };
    assert_eq!(invited::can_create_account(&mut logged_in), Ok(true));
}

#[test]
fn with_nobody_logged_in_can_create_account_is_what_the_invite_says() {
    assert_eq!(
        [
            invited::can_create_account(&mut arriving(Ok(Some(true)))),
            invited::can_create_account(&mut arriving(Ok(Some(false)))),
            invited::can_create_account(&mut arriving(Ok(None)))
        ],
        [Ok(true), Ok(false), Ok(false)]
    );
}

#[test]
fn can_create_account_answers_a_failed_read_of_the_invite_as_its_error_and_never_as_false() {
    assert_eq!(
        invited::can_create_account(&mut arriving(Err(DOWN))),
        Err(DOWN)
    );
}

#[test]
fn create_account_is_made_by_the_account_that_is_logged_in() {
    let logged_in = Played {
        logged_in: true,
        ..arriving(Ok(None))
    };
    assert_eq!(
        create(logged_in),
        (
            Ok("the key of alice1".to_string()),
            steps(&["alice1 is created by the account logged in"])
        )
    );
}

#[test]
fn create_account_is_made_with_the_invite_where_nobody_is_logged_in() {
    assert_eq!(
        create(arriving(Ok(Some(true)))),
        (
            Ok("the key of alice1".to_string()),
            steps(&[
                "the invite is asked for",
                "alice1 is created with the invite"
            ])
        )
    );
}

#[test]
fn create_account_cannot_where_no_invite_can_make_one() {
    assert_eq!(
        [
            create(arriving(Ok(Some(false)))).0,
            create(arriving(Ok(None))).0
        ],
        [Err("Cannot create account"), Err("Cannot create account")]
    );
}

#[test]
fn create_account_answers_a_failed_read_of_the_invite_as_its_error_and_not_as_cannot() {
    assert_eq!(
        create(arriving(Err(DOWN))),
        (Err(DOWN), steps(&["the invite is asked for"]))
    );
}

// ---------------------------------------------------------------------------
// THE SIGN-IN (`connect-account`) AND THE INVITE (`accept-invite`): two calls.

/// THE SIGN-IN DOES NOT READ THE INVITE: an invite that cannot be read does
/// not stand between a person and their log-in. (It was read here, and a read
/// that failed failed the sign-in.)
#[test]
fn connect_account_is_not_failed_by_an_invite_that_cannot_be_read() {
    assert_eq!(connect(arriving(Err(DOWN))).0, Ok(()));
}

#[test]
fn connect_account_connects_and_logs_in_and_does_nothing_else_where_there_is_an_invite() {
    assert_eq!(
        connect(arriving(Ok(Some(true)))).1,
        steps(&["alice1 is connected", "alice1 is logged in"])
    );
}

#[test]
fn connect_account_answers_a_log_in_that_failed_and_takes_the_connection_back() {
    let no_login = Played {
        logging_in: Err(NO_LOGIN),
        ..arriving(Ok(Some(true)))
    };
    assert_eq!(
        connect(no_login),
        (
            Err(NO_LOGIN),
            steps(&[
                "alice1 is connected",
                "the connection of alice1 is taken back"
            ])
        )
    );
}

#[test]
fn accept_invite_is_accepted_by_the_account_logged_in_whatever_the_invite_can_create() {
    let accepted = || {
        (
            Ok(()),
            steps(&["the invite is asked for", "the invite is accepted"]),
        )
    };
    assert_eq!(
        [
            accept(logged_in(Ok(Some(true)))),
            accept(logged_in(Ok(Some(false))))
        ],
        [accepted(), accepted()]
    );
}

#[test]
fn accept_invite_adds_nothing_and_is_no_failure_where_there_is_no_invite() {
    assert_eq!(
        accept(logged_in(Ok(None))),
        (Ok(()), steps(&["the invite is asked for"]))
    );
}

/// (The invite is asked for first: with none there is nothing to accept,
/// whoever is or is not logged in.)
#[test]
fn accept_invite_is_no_failure_with_no_invite_and_nobody_logged_in() {
    assert_eq!(accept(arriving(Ok(None))).0, Ok(()));
}

#[test]
fn accept_invite_adds_nothing_where_nobody_is_logged_in() {
    assert_eq!(
        accept(arriving(Ok(Some(true)))),
        (Err(NOBODY), steps(&["the invite is asked for"]))
    );
}

#[test]
fn accept_invite_answers_a_failed_read_of_the_invite_as_its_error_and_never_as_no_invite() {
    assert_eq!(
        accept(logged_in(Err(DOWN))),
        (Err(DOWN), steps(&["the invite is asked for"]))
    );
}

/// THE LOG-IN IS NOT TOUCHED: the person is signed in, and the caller says
/// so. (Nothing here takes a connection back.)
#[test]
fn accept_invite_answers_an_acceptance_that_failed_and_touches_nothing_of_the_log_in() {
    let not_accepted = Played {
        accepting: Err(DOWN),
        ..logged_in(Ok(Some(true)))
    };
    assert_eq!(
        accept(not_accepted),
        (Err(DOWN), steps(&["the invite is asked for"]))
    );
}
