//! The login prompt (src/prompt.rs): what `can-create-account`,
//! `create-account` and `connect-account` answer, with a played host in the
//! plugin's place.
//!
//! WHAT IS HELD: an account can be created here exactly where an account is
//! logged in to the app the prompt is for, and it is that account that
//! creates it; a creation that failed is answered in its own words and not as
//! "Cannot create account"; the sign-in connects the account, logs it in and
//! does nothing else; and a log-in that failed is the error, with the
//! connection taken back. (A failed log-in was dropped once, and the call
//! answered as after a log-in.)

#[path = "../src/prompt.rs"]
mod prompt;

use prompt::Prompt;

/// A played host and auth plugin: what each of them answers, and what was
/// done, in order.
struct Played {
    logged_in: bool,
    creating: Result<(), &'static str>,
    logging_in: Result<(), &'static str>,
    done: Vec<String>,
}

/// Nobody is logged in to the app; every step goes through.
fn arriving() -> Played {
    Played {
        logged_in: false,
        creating: Ok(()),
        logging_in: Ok(()),
        done: Vec::new(),
    }
}

/// Somebody is logged in to the app; every step goes through.
fn logged_in() -> Played {
    Played {
        logged_in: true,
        ..arriving()
    }
}

impl Prompt for Played {
    type Failed = &'static str;

    fn is_logged_in(&mut self) -> bool {
        self.logged_in
    }

    fn create_as_user(&mut self, name: &str) -> Result<String, &'static str> {
        self.creating?;
        self.done
            .push(format!("{name} is created by the account logged in"));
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
}

/// The words a creation failed with, as the auth plugin says them.
const NOT_MADE: &str = "Account already exists: alice1";
/// The words a log-in failed with.
const NO_LOGIN: &str = "Account not found: alice1";

fn steps(done: &[&str]) -> Vec<String> {
    done.iter().map(|step| step.to_string()).collect()
}

/// What `create-account` answered, and what had been done.
fn create(mut played: Played) -> (Result<String, &'static str>, Vec<String>) {
    let answer = prompt::create_account(&mut played, "alice1");
    (answer, played.done)
}

/// What `connect-account` answered, and what had been done.
fn connect(mut played: Played) -> (Result<(), &'static str>, Vec<String>) {
    let answer = prompt::connect_account(&mut played, "alice1");
    (answer, played.done)
}

#[test]
fn an_account_that_is_logged_in_can_create_one() {
    assert!(prompt::can_create_account(&mut logged_in()));
}

#[test]
fn with_nobody_logged_in_no_account_can_be_created() {
    assert!(!prompt::can_create_account(&mut arriving()));
}

#[test]
fn create_account_is_made_by_the_account_that_is_logged_in() {
    assert_eq!(
        create(logged_in()),
        (
            Ok("the key of alice1".to_string()),
            steps(&["alice1 is created by the account logged in"])
        )
    );
}

#[test]
fn create_account_cannot_where_nobody_is_logged_in_and_makes_nothing() {
    assert_eq!(
        create(arriving()),
        (Err("Cannot create account"), steps(&[]))
    );
}

/// (It is not "Cannot create account": that says nobody is logged in.)
#[test]
fn create_account_answers_a_creation_that_failed_in_its_own_words() {
    let not_made = Played {
        creating: Err(NOT_MADE),
        ..logged_in()
    };
    assert_eq!(create(not_made), (Err(NOT_MADE), steps(&[])));
}

#[test]
fn connect_account_connects_then_logs_in_and_does_nothing_else() {
    assert_eq!(
        connect(arriving()),
        (
            Ok(()),
            steps(&["alice1 is connected", "alice1 is logged in"])
        )
    );
}

#[test]
fn connect_account_answers_a_log_in_that_failed_and_takes_the_connection_back() {
    let no_login = Played {
        logging_in: Err(NO_LOGIN),
        ..arriving()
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
