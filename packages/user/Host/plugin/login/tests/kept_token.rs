//! A log-in to an app (src/kept_token.rs), down to the node's cookie door and
//! host:auth's store (host:auth's src/cookie.rs, which the log-in calls
//! through `set-session`): ONE played world in the plugins' place, so that
//! what the cookie is and what is kept afterwards are read from the played
//! door and the played store.
//!
//! THE FAULTS: the answer of the cookie door was not read. A token the node
//! refused (403: no session of this network) was kept as if its cookie had
//! been set, and the log-in went on: the token of the account logged in
//! before was retired, and the app was recorded as logged in as an account
//! that had no session at its host. A request to the door that was not
//! answered stopped the plugin.
//!
//! THE PLAYED NODE ANSWERS BY DOOR: the shop's cookie door, for a body that
//! is the session cookie of thirty days, and nothing else. A request to any
//! other address, and any other body, ends the test in words that name it.
//!
//! AND THE GIVE-UP OF A TOKEN THE NODE PASSED OVER (gofractally/psibase#3440:
//! src/passed_over.rs, down to host:auth's `forget-passed-over`, which is the
//! refusal's own lines of src/cookie.rs), in the same played world: the row
//! that holds that very token is deleted, the node is asked nothing, the
//! cookie and the app's user stand, and the log-in that follows offers the
//! node the old token nowhere.

// (`clear-session` is under tests/sign_out.rs.)
#[allow(dead_code)]
#[path = "../../auth/src/cookie.rs"]
mod cookie;
#[path = "../src/kept_token.rs"]
mod kept_token;
#[path = "../src/passed_over.rs"]
mod passed_over;
// (The log-in's refusal of one of the node's own services is under
// tests/adopt.rs.)
#[path = "../src/node_own.rs"]
mod node_own;

use cookie::Node;
use kept_token::Host;
use std::collections::BTreeMap;

const ALICE: &str = "alice";
const BOB: &str = "bob";
const SHOP: &str = "shop";
const SHOP_URL: &str = "https://shop.net.test";
/// The one door of the played node.
const DOOR: &str = "https://shop.net.test/common/set-host-cookie";
/// The words of a request that was not answered, as the supervisor says them.
const NOT_REACHED: &str = "Http request error: the node did not answer";
/// The words a sign-in failed with.
const NO_KEY: &str = "the vault keeps no key the network takes for alice";

/// What the played node's cookie door does with a request.
#[derive(Clone, Copy)]
enum Door {
    /// As the node does: 200 and the cookie for a token that is a session,
    /// 403 and no cookie for any other.
    Node,
    /// This status for any token; with a 2xx, the cookie as well.
    Says(u32),
    /// The request is not answered.
    NotReached,
}

/// The played node, host:auth's store, the sign-in and host:accounts.
struct Played {
    door: Door,
    /// The tokens the node takes as sessions.
    sessions: Vec<&'static str>,
    /// What a sign-in comes to: its token, or the words it failed with.
    sign_in: Result<&'static str, &'static str>,
    /// The session cookie of the shop's host.
    cookie: Option<String>,
    /// host:auth's rows: the token kept at the shop, by user.
    rows: BTreeMap<String, String>,
    /// The account logged in to the shop.
    user: Option<String>,
    /// What was asked and done, in order.
    done: Vec<String>,
}

/// BOB IS LOGGED IN TO THE SHOP, with a session the node takes as the
/// shop's cookie and as the token kept for him. `kept`: the token kept for
/// alice there, if any. A sign-in makes the token `new`, which the node
/// takes where `sessions` names it.
fn shop(kept: Option<&'static str>, sessions: &[&'static str]) -> Played {
    let mut rows = rows(&[(BOB, "bobs")]);
    if let Some(kept) = kept {
        rows.insert(ALICE.to_string(), kept.to_string());
    }
    Played {
        door: Door::Node,
        sessions: [&["bobs"][..], sessions].concat(),
        sign_in: Ok("new"),
        cookie: Some("bobs".to_string()),
        rows,
        user: Some(BOB.to_string()),
        done: Vec::new(),
    }
}

fn rows(kept: &[(&str, &str)]) -> BTreeMap<String, String> {
    kept.iter()
        .map(|(user, token)| (user.to_string(), token.to_string()))
        .collect()
}

fn steps(done: &[&str]) -> Vec<String> {
    done.iter().map(|step| step.to_string()).collect()
}

fn some(text: &str) -> Option<String> {
    Some(text.to_string())
}

/// The played world knows one app.
fn at_shop(app: &str) {
    assert_eq!(app, SHOP, "the played world knows the shop alone");
}

impl Node for Played {
    type Failed = String;

    fn app_url(&mut self, app: &str) -> String {
        at_shop(app);
        SHOP_URL.to_string()
    }

    fn post(&mut self, uri: &str, json: &str) -> Result<u32, String> {
        if uri != DOOR {
            panic!("The played node has no door at {uri}.");
        }
        let token = json
            .strip_prefix(r#"{"name": "SESSION", "value": ""#)
            .and_then(|rest| rest.strip_suffix(r#"", "maxAge": 2592000, "httpOnly": true}"#))
            .unwrap_or_else(|| {
                panic!("The played node's cookie door was sent what is no session cookie of thirty days: {json}")
            });
        let status = match self.door {
            Door::NotReached => {
                self.done
                    .push(format!("the door is asked to set {token}: no answer"));
                return Err(NOT_REACHED.to_string());
            }
            Door::Says(status) => status,
            Door::Node if self.sessions.iter().any(|taken| *taken == token) => 200,
            Door::Node => 403,
        };
        if (200..300).contains(&status) {
            self.cookie = Some(token.to_string());
        }
        self.done
            .push(format!("the door is asked to set {token}: {status}"));
        Ok(status)
    }

    fn kept(&mut self, user: &str, app: &str) -> Option<String> {
        at_shop(app);
        self.rows.get(user).cloned()
    }

    fn keep(&mut self, user: &str, app: &str, token: &str) {
        at_shop(app);
        self.rows.insert(user.to_string(), token.to_string());
        self.done.push(format!("{token} is kept for {user}"));
    }

    fn forget(&mut self, user: &str, app: &str) {
        at_shop(app);
        self.rows.remove(user);
        self.done
            .push(format!("the token kept for {user} is dropped"));
    }

    fn not_set(&mut self, words: String) -> String {
        words
    }
}

impl Host for Played {
    type Failed = String;

    fn current_user(&mut self, app: &str) -> Option<String> {
        at_shop(app);
        self.user.clone()
    }

    fn kept_token(&mut self, app: &str, user: &str) -> Option<String> {
        at_shop(app);
        self.rows.get(user).cloned()
    }

    fn sign_in(&mut self, app: &str, user: &str) -> Result<String, String> {
        at_shop(app);
        self.done
            .push(format!("a new sign-in of {user} is asked for"));
        self.sign_in.map(str::to_string).map_err(str::to_string)
    }

    /// host:auth's own `set-session`, over the same node and store.
    fn set_session(&mut self, user: &str, app: &str, token: &str) -> Result<bool, String> {
        cookie::set_session(self, user, app, token)
    }

    fn retire_user_token(&mut self, user: &str, app: &str) {
        at_shop(app);
        if let Some(token) = self.rows.remove(user) {
            self.done
                .push(format!("the token {token} kept for {user} is retired"));
        }
    }

    fn set_current_user(&mut self, user: &str, app: &str) {
        at_shop(app);
        self.user = Some(user.to_string());
        self.done.push(format!("{user} is the shop's user"));
    }

    fn connect(&mut self, user: &str, app: &str) {
        at_shop(app);
        self.done.push(format!("{user} is connected"));
    }

    fn new_token_refused(&mut self, words: String) -> String {
        words
    }

    fn not_an_app(&mut self, words: String) -> String {
        words
    }
}

/// The give-up's two doors. EACH WRITES DOWN THAT IT WAS ASKED, and for
/// what, so that a door asked once too often, or for another app, is read
/// from what it wrote.
impl passed_over::Host for Played {
    /// (The played world knows the shop alone: nobody is logged in anywhere
    /// else.)
    fn current_user(&mut self, app: &str) -> Option<String> {
        self.done
            .push(format!("who is logged in to {app} is asked"));
        if app == SHOP {
            self.user.clone()
        } else {
            None
        }
    }

    /// host:auth's own `forget-passed-over`, over the same store.
    fn forget_passed_over(&mut self, user: &str, app: &str, token: &str) -> bool {
        self.done.push(format!(
            "host:auth is asked to give up {token}, kept for {user}"
        ));
        cookie::give_up(self, user, app, token)
    }
}

/// What a call answered, and the world after it.
#[derive(Debug, PartialEq)]
struct After<Answer> {
    answer: Answer,
    /// The session cookie of the shop's host.
    cookie: Option<String>,
    /// The tokens host:auth keeps at the shop, by user.
    rows: BTreeMap<String, String>,
    /// The account logged in to the shop.
    user: Option<String>,
    /// What was asked and done, in order.
    done: Vec<String>,
}

fn after<Answer>(answer: Answer, played: Played) -> After<Answer> {
    After {
        answer,
        cookie: played.cookie,
        rows: played.rows,
        user: played.user,
        done: played.done,
    }
}

/// A log-in of alice to the shop: what it answered, and the world after it.
fn log_in(mut played: Played) -> After<Result<(), String>> {
    let answer = kept_token::login(&mut played, ALICE, SHOP);
    after(answer, played)
}

/// THE WORLD AFTER A LOG-IN THAT FAILED BEFORE ANYTHING WAS RECORDED: the
/// shop's cookie is bob's, bob is its user and his token is kept and not
/// retired. `kept`: what is kept for alice.
fn bob_still(answer: &str, kept: Option<&str>, done: &[&str]) -> After<Result<(), String>> {
    let mut left = rows(&[(BOB, "bobs")]);
    if let Some(kept) = kept {
        left.insert(ALICE.to_string(), kept.to_string());
    }
    After {
        answer: Err(answer.to_string()),
        cookie: some("bobs"),
        rows: left,
        user: some(BOB),
        done: steps(done),
    }
}

/// THE FAULT: a log-in signed where the token kept for the app is still a
/// session: a signature, and with it a question to the person where the key
/// has to be unlocked first, for nothing.
#[test]
fn a_kept_token_the_node_takes_is_set_and_nothing_is_signed() {
    assert_eq!(
        log_in(shop(Some("kept"), &["kept"])),
        After {
            answer: Ok(()),
            cookie: some("kept"),
            rows: rows(&[(ALICE, "kept")]),
            user: some(ALICE),
            done: steps(&[
                "the door is asked to set kept: 200",
                "kept is kept for alice",
                "the token bobs kept for bob is retired",
                "alice is the shop's user",
                "alice is connected",
            ]),
        }
    );
}

/// THE FAULT: the refused token taken for a cookie that was set (the app
/// recorded as alice's with bob's cookie still at its host, and bob's token
/// retired); or the dead token left in the store; or no new sign-in; or the
/// account logged in before retired BEFORE the cookie is the new account's.
#[test]
fn a_kept_token_the_node_refuses_is_dropped_and_the_log_in_is_signed_anew_once() {
    assert_eq!(
        log_in(shop(Some("old"), &["new"])),
        After {
            answer: Ok(()),
            cookie: some("new"),
            rows: rows(&[(ALICE, "new")]),
            user: some(ALICE),
            done: steps(&[
                "the door is asked to set old: 403",
                "the token kept for alice is dropped",
                "a new sign-in of alice is asked for",
                "the door is asked to set new: 200",
                "new is kept for alice",
                "the token bobs kept for bob is retired",
                "alice is the shop's user",
                "alice is connected",
            ]),
        }
    );
}

/// THE FAULT: a second sign-in asked for (and a third: a node that takes no
/// sign-in of the account would be asked without end, each one a signature);
/// or the refusal passed over and the log-in recorded; or anything of bob's
/// touched by a log-in that failed.
#[test]
fn a_new_token_the_node_refuses_too_is_an_error_in_words_and_bob_is_left_as_he_was() {
    assert_eq!(
        log_in(shop(Some("old"), &[])),
        bob_still(
            "Could not log alice in to shop: the network did not take the new sign-in. Nothing was changed.",
            None,
            &[
                "the door is asked to set old: 403",
                "the token kept for alice is dropped",
                "a new sign-in of alice is asked for",
                "the door is asked to set new: 403",
            ]
        )
    );
}

/// THE FAULT: a request that was not answered taken for the node's refusal:
/// a token that may be good dropped, and a sign-in asked for (a signature)
/// while the node cannot be reached; or the plugin stopped (it was an
/// `unwrap`).
#[test]
fn a_door_that_is_not_reached_is_an_error_and_the_kept_token_is_not_dropped() {
    let unreached = Played {
        door: Door::NotReached,
        ..shop(Some("kept"), &["kept"])
    };
    assert_eq!(
        log_in(unreached),
        bob_still(
            NOT_REACHED,
            Some("kept"),
            &["the door is asked to set kept: no answer"]
        )
    );
}

/// THE FAULT: any answer that is not 2xx taken for "no session" (a good
/// token dropped and a sign-in asked for where the door itself is at fault),
/// or an answer below 400 taken for a cookie that was set.
#[test]
fn any_other_answer_of_the_door_is_an_error_in_words_and_the_kept_token_is_not_dropped() {
    let said = |status: u32| {
        log_in(Played {
            door: Door::Says(status),
            ..shop(Some("kept"), &["kept"])
        })
    };
    let not_set = |status: u32| {
        bob_still(
            &format!("The session of shop was not set: its host answered {status}."),
            Some("kept"),
            &[format!("the door is asked to set kept: {status}").as_str()],
        )
    };
    assert_eq!(
        [199, 300, 400, 401, 404, 502].map(said),
        [199, 300, 400, 401, 404, 502].map(not_set)
    );
}

/// THE FAULT: only a 200 taken for a cookie that was set: the node's cookie
/// set and the log-in failed, or a sign-in asked for with a good token kept.
#[test]
fn any_2xx_is_a_cookie_that_was_set() {
    let said = |status: u32| {
        let it = log_in(Played {
            door: Door::Says(status),
            ..shop(Some("kept"), &["kept"])
        });
        (it.answer, it.cookie, it.rows, it.user)
    };
    let set = || {
        (
            Ok::<(), String>(()),
            some("kept"),
            rows(&[(ALICE, "kept")]),
            some(ALICE),
        )
    };
    assert_eq!([200, 204, 299].map(said), [set(), set(), set()]);
}

/// THE ROAD TO THE SIGN-IN PAGES: this device keeps no key the network
/// takes for the account, so the new sign-in fails, in its own words.
/// THE FAULT: those words lost, or the log-in recorded; or the dead token
/// kept, to be offered to the node again at every log-in.
#[test]
fn a_sign_in_that_fails_after_the_refusal_is_its_own_error_and_bob_is_left_as_he_was() {
    let no_key = Played {
        sign_in: Err(NO_KEY),
        ..shop(Some("old"), &[])
    };
    assert_eq!(
        log_in(no_key),
        bob_still(
            NO_KEY,
            None,
            &[
                "the door is asked to set old: 403",
                "the token kept for alice is dropped",
                "a new sign-in of alice is asked for",
            ]
        )
    );
}

/// THE FAULT: the new token set as the cookie and not kept: the app's
/// plugins have no token for alice, and the next log-in signs again.
#[test]
fn with_no_token_kept_and_nobody_logged_in_the_log_in_is_signed_once_and_its_token_kept() {
    let first = Played {
        cookie: None,
        rows: rows(&[]),
        user: None,
        sessions: vec!["new"],
        ..shop(None, &[])
    };
    assert_eq!(
        log_in(first),
        After {
            answer: Ok(()),
            cookie: some("new"),
            rows: rows(&[(ALICE, "new")]),
            user: some(ALICE),
            done: steps(&[
                "a new sign-in of alice is asked for",
                "the door is asked to set new: 200",
                "new is kept for alice",
                "alice is the shop's user",
                "alice is connected",
            ]),
        }
    );
}

/// THE FAULT: the account that logs in taken for "the account logged in
/// before": its own token retired the moment it was set.
#[test]
fn logging_in_again_as_the_account_that_is_logged_in_retires_nothing() {
    let again = Played {
        cookie: some("kept"),
        rows: rows(&[(ALICE, "kept")]),
        user: some(ALICE),
        sessions: vec!["kept"],
        ..shop(None, &[])
    };
    assert_eq!(
        log_in(again),
        After {
            answer: Ok(()),
            cookie: some("kept"),
            rows: rows(&[(ALICE, "kept")]),
            user: some(ALICE),
            done: steps(&[
                "the door is asked to set kept: 200",
                "kept is kept for alice",
                "alice is the shop's user",
                "alice is connected",
            ]),
        }
    );
}

/// host:auth's `set-session` by itself. THE FAULT: a refusal of ONE token
/// deleting the row that holds ANOTHER, which the node was not asked about.
#[test]
fn a_refused_token_drops_only_the_row_that_holds_that_very_token() {
    let mut played = shop(Some("kept"), &["kept"]);
    let answer = cookie::set_session(&mut played, ALICE, SHOP, "other");
    assert_eq!(
        after(answer, played),
        After {
            answer: Ok(false),
            cookie: some("bobs"),
            rows: rows(&[(ALICE, "kept"), (BOB, "bobs")]),
            user: some(BOB),
            done: steps(&["the door is asked to set other: 403"]),
        }
    );
}

/// host:auth's `forget-passed-over` by itself: the node passed the token
/// kept for alice over, on a request of the app's. THE FAULT: the row left
/// (the dead token goes out again with every request the plugins make for
/// the app); or the node asked (it has said that the token is no session:
/// there is nothing to end, and the token is not sent once more); or the
/// app's cookie or its user touched (the give-up is no sign-out).
#[test]
fn a_token_the_node_passed_over_is_given_up_and_the_node_is_asked_nothing() {
    let mut played = shop(Some("old"), &[]);
    let answer = cookie::give_up(&mut played, ALICE, SHOP, "old");
    assert_eq!(
        after(answer, played),
        After {
            answer: true,
            cookie: some("bobs"),
            rows: rows(&[(BOB, "bobs")]),
            user: some(BOB),
            done: steps(&["the token kept for alice is dropped"]),
        }
    );
}

/// THE FAULT: the give-up of ONE token deleting the row that holds ANOTHER
/// (a token another tab was given in between, which the node was not asked
/// about), or saying that it dropped a row where none is kept.
#[test]
fn giving_up_one_token_leaves_the_row_that_holds_another() {
    let given_up = |kept: Option<&'static str>| {
        let mut played = shop(kept, &[]);
        let answer = cookie::give_up(&mut played, ALICE, SHOP, "old");
        after(answer, played)
    };
    let left = |kept: &[(&str, &str)]| After {
        answer: false,
        cookie: some("bobs"),
        rows: rows(kept),
        user: some(BOB),
        done: steps(&[]),
    };
    assert_eq!(
        [given_up(Some("kept")), given_up(None)],
        [
            left(&[(ALICE, "kept"), (BOB, "bobs")]),
            left(&[(BOB, "bobs")])
        ]
    );
}

/// host:login's `forget-passed-over-for` (src/passed_over.rs): the app and
/// the token are given, the account is read. ALICE IS LOGGED IN TO THE SHOP,
/// whose cookie and whose kept token are the one the node passed over; bob's
/// token is kept there too. THE FAULT: the account taken from another app
/// than the one named (the supervisor's own, say: another account's row
/// would be compared, or none); or anything asked besides host:auth's one
/// function (a door, a log-in, a log-out: the cookie and the app's user
/// would not stand).
#[test]
fn the_give_up_is_for_the_account_logged_in_to_that_app_and_asks_host_auth_alone() {
    let mut played = Played {
        cookie: some("old"),
        rows: rows(&[(ALICE, "old"), (BOB, "bobs")]),
        user: some(ALICE),
        ..shop(None, &[])
    };
    let answer = passed_over::give_up(&mut played, SHOP, "old");
    assert_eq!(
        after(answer, played),
        After {
            answer: true,
            cookie: some("old"),
            rows: rows(&[(BOB, "bobs")]),
            user: some(ALICE),
            done: steps(&[
                "who is logged in to shop is asked",
                "host:auth is asked to give up old, kept for alice",
                "the token kept for alice is dropped",
            ]),
        }
    );
}

/// THE FAULT: host:auth asked although nobody is logged in to the app (for
/// an account of no name, or for whoever a row is kept for: a token would
/// be dropped that no log-in at this app stands behind).
#[test]
fn with_nobody_logged_in_to_the_app_nothing_is_given_up_and_host_auth_is_not_asked() {
    let mut played = Played {
        cookie: None,
        rows: rows(&[(ALICE, "old")]),
        user: None,
        ..shop(None, &[])
    };
    let answer = passed_over::give_up(&mut played, SHOP, "old");
    assert_eq!(
        after(answer, played),
        After {
            answer: false,
            cookie: None,
            rows: rows(&[(ALICE, "old")]),
            user: None,
            done: steps(&["who is logged in to shop is asked"]),
        }
    );
}

/// THE LOG-IN THAT FOLLOWS A GIVE-UP, in the state the give-up leaves: alice
/// is still the shop's user, the shop's cookie is still the old token, and
/// no token is kept for her. THE FAULT: a give-up that says it dropped the
/// row and dropped nothing: the log-in offers the node the old token once
/// more at the cookie door.
#[test]
fn after_the_give_up_the_log_in_offers_the_node_the_old_token_nowhere_and_is_signed_once() {
    let mut played = Played {
        cookie: some("old"),
        rows: rows(&[(ALICE, "old")]),
        user: some(ALICE),
        sessions: vec!["new"],
        ..shop(None, &[])
    };
    let given_up = passed_over::give_up(&mut played, SHOP, "old");
    let answer = kept_token::login(&mut played, ALICE, SHOP);
    assert_eq!(
        after((given_up, answer), played),
        After {
            answer: (true, Ok(())),
            cookie: some("new"),
            rows: rows(&[(ALICE, "new")]),
            user: some(ALICE),
            done: steps(&[
                "who is logged in to shop is asked",
                "host:auth is asked to give up old, kept for alice",
                "the token kept for alice is dropped",
                "a new sign-in of alice is asked for",
                "the door is asked to set new: 200",
                "new is kept for alice",
                "alice is the shop's user",
                "alice is connected",
            ]),
        }
    );
}
