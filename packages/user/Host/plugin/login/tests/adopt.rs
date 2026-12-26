//! An adoption of an account for an app and the log-in of a known account
//! (src/adopt.rs): ONE played world in the plugins' place. EVERY DOOR OF IT
//! WRITES DOWN THAT IT WAS ASKED, so what was asked and done, and in which
//! order, is read from what it wrote.
//!
//! THE PLAYED WORLD: the network has the account alice, whose key is
//! `alices`, and this device knows alice; it has no carol and knows none.

#[path = "../src/adopt.rs"]
mod adopt;

const ALICE: &str = "alice";
/// An account the network does not have and this device does not know.
const CAROL: &str = "carol";
/// alice's key.
const KEY: &str = "alices";
const SHOP: &str = "shop";
/// The words the import of a key failed with.
const NOT_KEPT: &str = "the key store did not take the key";
/// The words a log-in failed with.
const NO_KEY: &str = "the vault keeps no key the network takes for alice";

struct Played {
    /// The words the import of a key fails with, where it fails.
    import_fails: Option<&'static str>,
    /// The words a log-in fails with, where it fails.
    login_fails: Option<&'static str>,
    /// What was asked and done, in order.
    done: Vec<String>,
}

/// The played world, where a key is imported and a log-in succeeds.
fn world() -> Played {
    Played {
        import_fails: None,
        login_fails: None,
        done: Vec::new(),
    }
}

/// The played world, where the key store takes no key.
fn no_import() -> Played {
    Played {
        import_fails: Some(NOT_KEPT),
        ..world()
    }
}

/// The played world, where a log-in fails.
fn no_log_in() -> Played {
    Played {
        login_fails: Some(NO_KEY),
        ..world()
    }
}

impl adopt::Host for Played {
    type Failed = String;

    fn check_account(&mut self, account: &str) -> Result<(), String> {
        self.done
            .push(format!("the network is asked for {account}"));
        if account == ALICE {
            Ok(())
        } else {
            Err(format!("Account not found: {account}"))
        }
    }

    fn check_key(&mut self, account: &str, key: &str) -> Result<(), String> {
        self.done
            .push(format!("the key {key} is tried for {account}"));
        if account == ALICE && key == KEY {
            Ok(())
        } else {
            Err(format!("Key cannot authorize account: {account}"))
        }
    }

    fn import_key(&mut self, key: &str) -> Result<(), String> {
        match self.import_fails {
            Some(words) => {
                self.done.push(format!("the import of the key {key} fails"));
                Err(words.to_string())
            }
            None => {
                self.done.push(format!("the key {key} is imported"));
                Ok(())
            }
        }
    }

    fn known(&mut self, account: &str) -> Result<(), String> {
        self.done
            .push(format!("this device is asked for {account}"));
        if account == ALICE {
            Ok(())
        } else {
            Err(format!("Account is not known to this device: {account}"))
        }
    }

    fn make_known(&mut self, account: &str) {
        self.done.push(format!("{account} is known to this device"));
    }

    fn login(&mut self, account: &str, app: &str) -> Result<(), String> {
        match self.login_fails {
            Some(words) => {
                self.done
                    .push(format!("a log-in of {account} to {app} fails"));
                Err(words.to_string())
            }
            None => {
                self.done.push(format!("{account} is logged in to {app}"));
                Ok(())
            }
        }
    }

    fn add_connected_app(&mut self, account: &str, app: &str) {
        self.done.push(format!("{app} is among {account}'s apps"));
    }
}

/// What a call answered, and what the played world was asked and did.
#[derive(Debug, PartialEq)]
struct After {
    answer: Result<(), String>,
    done: Vec<String>,
}

fn steps(done: &[&str]) -> Vec<String> {
    done.iter().map(|step| step.to_string()).collect()
}

/// The call succeeded after these steps.
fn went(done: &[&str]) -> After {
    After {
        answer: Ok(()),
        done: steps(done),
    }
}

/// The call failed in these words after these steps.
fn failed(words: &str, done: &[&str]) -> After {
    After {
        answer: Err(words.to_string()),
        done: steps(done),
    }
}

/// An adoption of `account` with `key` for `app`.
fn adopt_with_key(mut played: Played, account: &str, key: &str, app: &str) -> After {
    let answer = adopt::adopt_account(&mut played, account, key, app);
    After {
        answer,
        done: played.done,
    }
}

/// An adoption of `account`, whose key the key vault holds, for `app`.
fn adopt_from_vault(mut played: Played, account: &str, app: &str) -> After {
    let answer = adopt::adopt_vault_account(&mut played, account, app);
    After {
        answer,
        done: played.done,
    }
}

/// The log-in of `account`, as one this device knows, to `app`.
fn log_in_known(mut played: Played, account: &str, app: &str) -> After {
    let answer = adopt::login_for(&mut played, app, account);
    After {
        answer,
        done: played.done,
    }
}

// ---------------------------------------------------------------------------
// AN ADOPTION WITH A KEY
// ---------------------------------------------------------------------------

/// THE FAULT: a step left out, or two in the other order: the account made
/// known before its key is imported, or the app recorded before the log-in.
#[test]
fn an_adoption_with_a_key_checks_then_stores_the_key_then_logs_in_then_records_the_app() {
    assert_eq!(
        adopt_with_key(world(), ALICE, KEY, SHOP),
        went(&[
            "the network is asked for alice",
            "the key alices is tried for alice",
            "the key alices is imported",
            "alice is known to this device",
            "alice is logged in to shop",
            "shop is among alice's apps",
        ])
    );
}

/// THE FAULT: the answer of the network about the account passed over.
#[test]
fn an_adoption_with_a_key_for_an_account_the_network_does_not_have_stores_nothing() {
    assert_eq!(
        adopt_with_key(world(), CAROL, KEY, SHOP),
        failed(
            "Account not found: carol",
            &["the network is asked for carol"]
        )
    );
}

/// THE FAULT: a key the network does not take for the account imported, and
/// the account made known and logged in with it.
#[test]
fn an_adoption_with_a_key_the_network_does_not_take_stores_nothing() {
    assert_eq!(
        adopt_with_key(world(), ALICE, "bobs", SHOP),
        failed(
            "Key cannot authorize account: alice",
            &[
                "the network is asked for alice",
                "the key bobs is tried for alice",
            ]
        )
    );
}

/// THE FAULT: the failure of the import passed over: the account made known
/// with no key kept for it, and a log-in tried.
#[test]
fn an_adoption_with_a_key_the_key_store_does_not_take_makes_no_account_known() {
    assert_eq!(
        adopt_with_key(no_import(), ALICE, KEY, SHOP),
        failed(
            NOT_KEPT,
            &[
                "the network is asked for alice",
                "the key alices is tried for alice",
                "the import of the key alices fails",
            ]
        )
    );
}

/// THE FAULT: the failure of the log-in passed over: the app recorded as one
/// the account was entered into, and the adoption answered as done.
#[test]
fn an_adoption_with_a_key_whose_log_in_fails_records_no_app() {
    assert_eq!(
        adopt_with_key(no_log_in(), ALICE, KEY, SHOP),
        failed(
            NO_KEY,
            &[
                "the network is asked for alice",
                "the key alices is tried for alice",
                "the key alices is imported",
                "alice is known to this device",
                "a log-in of alice to shop fails",
            ]
        )
    );
}

// ---------------------------------------------------------------------------
// AN ADOPTION OF AN ACCOUNT WHOSE KEY THE KEY VAULT HOLDS
// ---------------------------------------------------------------------------

/// THE FAULT: a step left out, or the account made known before the log-in
/// that its key signs.
#[test]
fn an_adoption_from_the_vault_logs_in_before_anything_is_stored() {
    assert_eq!(
        adopt_from_vault(world(), ALICE, SHOP),
        went(&[
            "the network is asked for alice",
            "alice is logged in to shop",
            "alice is known to this device",
            "shop is among alice's apps",
        ])
    );
}

/// THE FAULT: the answer of the network about the account passed over.
#[test]
fn an_adoption_from_the_vault_for_an_account_the_network_does_not_have_tries_no_log_in() {
    assert_eq!(
        adopt_from_vault(world(), CAROL, SHOP),
        failed(
            "Account not found: carol",
            &["the network is asked for carol"]
        )
    );
}

/// THE FAULT: the failure of the log-in passed over: the account made known
/// and the app recorded with no log-in.
#[test]
fn an_adoption_from_the_vault_whose_log_in_fails_stores_nothing() {
    assert_eq!(
        adopt_from_vault(no_log_in(), ALICE, SHOP),
        failed(
            NO_KEY,
            &[
                "the network is asked for alice",
                "a log-in of alice to shop fails",
            ]
        )
    );
}

// ---------------------------------------------------------------------------
// THE LOG-IN OF A KNOWN ACCOUNT
// ---------------------------------------------------------------------------

/// THE FAULT: a step left out, or the app recorded before the log-in.
#[test]
fn a_known_account_is_logged_in_and_then_the_app_is_recorded() {
    assert_eq!(
        log_in_known(world(), ALICE, SHOP),
        went(&[
            "this device is asked for alice",
            "alice is logged in to shop",
            "shop is among alice's apps",
        ])
    );
}

/// THE FAULT: an account this device does not know logged in by this road.
#[test]
fn an_account_this_device_does_not_know_is_not_logged_in() {
    assert_eq!(
        log_in_known(world(), CAROL, SHOP),
        failed(
            "Account is not known to this device: carol",
            &["this device is asked for carol"]
        )
    );
}

/// THE FAULT: the failure of the log-in passed over: the app recorded.
#[test]
fn a_known_account_whose_log_in_fails_records_no_app() {
    assert_eq!(
        log_in_known(no_log_in(), ALICE, SHOP),
        failed(
            NO_KEY,
            &[
                "this device is asked for alice",
                "a log-in of alice to shop fails",
            ]
        )
    );
}
