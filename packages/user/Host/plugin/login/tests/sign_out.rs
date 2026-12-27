//! Logging out of an app, disconnecting an account from one and forgetting
//! an account on this device (src/sign_out.rs), and the login prompt's
//! `remove-account` (its src/remove_account.rs, which calls the disconnect),
//! down to the node's cookie door and host:auth's store (host:auth's
//! src/cookie.rs, `clear-session`): ONE played world in the plugins' place,
//! so that the cookies, the tokens kept, who is logged in where and who is
//! connected to what are read from it after each call.
//!
//! THE FAULTS: the answer of the cookie door was not read. The token was
//! retired, and an app recorded as left, before its cookie was asked for,
//! and the token's row was deleted whatever the door had answered: a
//! sign-out whose cookie was still at the app's host left nothing to say so.
//! A request to the door that was not answered stopped the plugin, with half
//! of the sign-out done and no words: four of the exports that end here had
//! no `result` to hand a failure on with.
//!
//! THE PLAYED NODE ANSWERS BY DOOR: the cookie door of each app's host, for
//! the body that takes the session cookie away, and nothing else. A request
//! to any other address, and any other body, ends the test in words that
//! name it.

// (`set-session` is under tests/kept_token.rs.)
#[allow(dead_code)]
#[path = "../../auth/src/cookie.rs"]
mod cookie;
#[path = "../../../LoginPrompt/plugin/src/remove_account.rs"]
mod remove_account;
#[path = "../src/sign_out.rs"]
mod sign_out;

use std::collections::{BTreeMap, BTreeSet};

const ALICE: &str = "alice";
const BOB: &str = "bob";
/// An account this device does not know.
const CAROL: &str = "carol";
const SHOP: &str = "shop";
const MAIL: &str = "mail";
const BANK: &str = "bank";
/// The app that stands for this device.
const HOST: &str = "host";
/// The apps of the played world.
const APPS: [&str; 4] = [SHOP, MAIL, BANK, HOST];
/// The one body the played cookie doors take.
const TAKES_AWAY: &str = r#"{"name": "SESSION", "value": "", "maxAge": 0, "httpOnly": true}"#;
/// The words of a request that was not answered, as the supervisor says them.
const NOT_REACHED: &str = "Http request error: the node did not answer";

/// What the cookie door of an app's host does with a request.
#[derive(Clone, Copy)]
enum Door {
    /// As the node does: 200, and the cookie is gone.
    Node,
    /// This status; with a 2xx, the cookie is gone as well.
    Says(u32),
    /// The request is not answered.
    NotReached,
}

/// What the played world holds.
#[derive(Clone, Debug, PartialEq)]
struct World {
    /// The session cookie at each app's host.
    cookies: BTreeMap<String, String>,
    /// host:auth's rows: the token kept for a user at an app.
    rows: BTreeMap<(String, String), String>,
    /// host:accounts: the account logged in to each app.
    users: BTreeMap<String, String>,
    /// host:accounts: the accounts connected to each app.
    connected: BTreeMap<String, BTreeSet<String>>,
    /// host:accounts: the apps each account is connected to, in the order
    /// they are answered in.
    apps: BTreeMap<String, Vec<String>>,
    /// The accounts the key vault holds a key for.
    keys: BTreeSet<String>,
}

/// The played node, host:auth's store, host:accounts and the key vault.
struct Played {
    /// What the cookie door of an app's host does. An app not named here:
    /// `Door::Node`.
    doors: BTreeMap<&'static str, Door>,
    world: World,
    /// What was asked and done, in order.
    done: Vec<String>,
}

fn pairs(of: &[(&str, &str)]) -> BTreeMap<String, String> {
    of.iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

fn rows(of: &[(&str, &str, &str)]) -> BTreeMap<(String, String), String> {
    of.iter()
        .map(|(user, app, token)| ((user.to_string(), app.to_string()), token.to_string()))
        .collect()
}

fn set(of: &[&str]) -> BTreeSet<String> {
    of.iter().map(|name| name.to_string()).collect()
}

fn sets(of: &[(&str, &[&str])]) -> BTreeMap<String, BTreeSet<String>> {
    of.iter()
        .map(|(key, names)| (key.to_string(), set(names)))
        .collect()
}

fn lists(of: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
    of.iter()
        .map(|(key, names)| {
            (
                key.to_string(),
                names.iter().map(|name| name.to_string()).collect(),
            )
        })
        .collect()
}

fn steps(done: &[&str]) -> Vec<String> {
    done.iter().map(|step| step.to_string()).collect()
}

/// THIS DEVICE KNOWS ALICE AND BOB. Alice is connected to the shop, the mail
/// and the bank, in that order, and logged in to the shop and the mail, each
/// with its cookie and its token kept. Bob is connected to the shop and the
/// bank and logged in to the bank. Nobody is logged in to the app that
/// stands for the device.
fn device() -> World {
    World {
        cookies: pairs(&[(SHOP, "a-shop"), (MAIL, "a-mail"), (BANK, "b-bank")]),
        rows: rows(&[
            (ALICE, SHOP, "a-shop"),
            (ALICE, MAIL, "a-mail"),
            (BOB, BANK, "b-bank"),
        ]),
        users: pairs(&[(SHOP, ALICE), (MAIL, ALICE), (BANK, BOB)]),
        connected: sets(&[
            (SHOP, &[ALICE, BOB]),
            (MAIL, &[ALICE]),
            (BANK, &[ALICE, BOB]),
            (HOST, &[ALICE, BOB]),
        ]),
        apps: lists(&[(ALICE, &[SHOP, MAIL, BANK]), (BOB, &[SHOP, BANK])]),
        keys: set(&[ALICE, BOB]),
    }
}

/// The device, with these doors.
fn played(doors: &[(&'static str, Door)]) -> Played {
    Played {
        doors: doors.iter().copied().collect(),
        world: device(),
        done: Vec::new(),
    }
}

/// THE DEVICE AFTER ALICE WAS LOGGED OUT OF THE SHOP: its cookie is gone,
/// her token there is no longer kept, and nobody is logged in to it.
fn out_of_the_shop() -> World {
    World {
        cookies: pairs(&[(MAIL, "a-mail"), (BANK, "b-bank")]),
        rows: rows(&[(ALICE, MAIL, "a-mail"), (BOB, BANK, "b-bank")]),
        users: pairs(&[(MAIL, ALICE), (BANK, BOB)]),
        ..device()
    }
}

/// THE DEVICE WITH ALICE OUT OF EVERY APP and no longer known: the cookies
/// of the shop and the mail are gone and her tokens are no longer kept; bob
/// is where he was. Her list of apps and her key are as the call that is
/// tested leaves them.
fn alice_gone(apps_of_alice: &[&str], keys: &[&str]) -> World {
    World {
        cookies: pairs(&[(BANK, "b-bank")]),
        rows: rows(&[(BOB, BANK, "b-bank")]),
        users: pairs(&[(BANK, BOB)]),
        connected: sets(&[(SHOP, &[BOB]), (MAIL, &[]), (BANK, &[BOB]), (HOST, &[BOB])]),
        apps: lists(&[(ALICE, apps_of_alice), (BOB, &[SHOP, BANK])]),
        keys: set(keys),
    }
}

impl cookie::Node for Played {
    type Failed = String;

    fn app_url(&mut self, app: &str) -> String {
        if !APPS.contains(&app) {
            panic!("The played world has no app {app}.");
        }
        format!("https://{app}.net.test")
    }

    fn post(&mut self, uri: &str, json: &str) -> Result<u32, String> {
        let app = APPS
            .into_iter()
            .find(|app| uri == format!("https://{app}.net.test/common/set-host-cookie"))
            .unwrap_or_else(|| panic!("The played node has no door at {uri}."));
        if json != TAKES_AWAY {
            panic!(
                "The cookie door of {app} was sent what does not take the session cookie away: {json}"
            );
        }
        let status = match self.doors.get(app).copied().unwrap_or(Door::Node) {
            Door::NotReached => {
                self.done.push(format!(
                    "the door of {app} is asked to take its cookie away: no answer"
                ));
                return Err(NOT_REACHED.to_string());
            }
            Door::Says(status) => status,
            Door::Node => 200,
        };
        if (200..300).contains(&status) {
            self.world.cookies.remove(app);
        }
        self.done.push(format!(
            "the door of {app} is asked to take its cookie away: {status}"
        ));
        Ok(status)
    }

    fn kept(&mut self, user: &str, app: &str) -> Option<String> {
        self.world
            .rows
            .get(&(user.to_string(), app.to_string()))
            .cloned()
    }

    fn keep(&mut self, user: &str, app: &str, token: &str) {
        panic!("A sign-out keeps no token: {token} for {user} at {app}.");
    }

    fn forget(&mut self, user: &str, app: &str) {
        self.world.rows.remove(&(user.to_string(), app.to_string()));
        self.done
            .push(format!("the token kept for {user} at {app} is dropped"));
    }

    fn not_set(&mut self, words: String) -> String {
        panic!("A sign-out sets no session: {words}");
    }
}

impl cookie::Clearing for Played {
    fn retire(&mut self, token: &str) {
        self.done
            .push(format!("the node is asked to retire {token}"));
    }

    fn not_cleared(&mut self, words: String) -> String {
        words
    }
}

impl sign_out::Host for Played {
    type Failed = String;

    fn current_user(&mut self, app: &str) -> Option<String> {
        self.world.users.get(app).cloned()
    }

    /// host:auth's own `clear-session`, over the same node and store.
    fn clear_session(&mut self, user: &str, app: &str) -> Result<(), String> {
        cookie::clear_session(self, user, app)
    }

    fn clear_current_user(&mut self, app: &str) {
        self.world.users.remove(app);
        self.done.push(format!("nobody is logged in to {app}"));
    }

    fn disconnect(&mut self, user: &str, app: &str) {
        if let Some(accounts) = self.world.connected.get_mut(app) {
            accounts.remove(user);
        }
        self.done.push(format!("{user} is disconnected from {app}"));
    }

    fn connected_accounts(&mut self, app: &str) -> Vec<String> {
        self.world
            .connected
            .get(app)
            .map(|accounts| accounts.iter().cloned().collect())
            .unwrap_or_default()
    }

    fn connected_apps(&mut self, account: &str) -> Vec<String> {
        self.world.apps.get(account).cloned().unwrap_or_default()
    }

    /// As host:accounts' table does it: the last app takes the place of the
    /// one that is removed.
    fn remove_connected_app(&mut self, account: &str, app: &str) {
        if let Some(apps) = self.world.apps.get_mut(account) {
            if let Some(at) = apps.iter().position(|it| it == app) {
                apps.swap_remove(at);
            }
        }
        self.done
            .push(format!("{app} is no app of {account} any more"));
    }

    fn delete_key(&mut self, account: &str) {
        self.world.keys.remove(account);
        self.done.push(format!("the key of {account} is deleted"));
    }
}

impl remove_account::Login for Played {
    type Failed = String;

    fn connected_apps(&mut self, account: &str) -> Vec<String> {
        sign_out::Host::connected_apps(self, account)
    }

    /// host:login's own `disconnect`, over the same world.
    fn disconnect(&mut self, account: &str, app: &str) -> Result<(), String> {
        sign_out::disconnect(self, account, app)
    }
}

/// What a call answered, the world after it, and what was asked and done.
type After = (Result<(), String>, World, Vec<String>);

fn after(answer: Result<(), String>, played: Played) -> After {
    (answer, played.world, played.done)
}

/// A call that failed with `words`, and CHANGED NOTHING: the device as it
/// was.
fn nothing_changed(words: &str, done: &[&str]) -> After {
    (Err(words.to_string()), device(), steps(done))
}

// ---------------------------------------------------------------------------
// host:auth's `clear-session`
// ---------------------------------------------------------------------------

fn clear_session(mut played: Played) -> After {
    let answer = cookie::clear_session(&mut played, ALICE, SHOP);
    after(answer, played)
}

/// THE FAULT: the token retired BEFORE the cookie door was asked (a door
/// that then fails leaves a cookie at the app's host whose token nothing
/// here can retire again); or the token dropped and not retired.
#[test]
fn clearing_a_session_takes_the_cookie_away_first_then_retires_the_token_and_drops_its_row() {
    assert_eq!(
        clear_session(played(&[])),
        (
            Ok(()),
            World {
                cookies: pairs(&[(MAIL, "a-mail"), (BANK, "b-bank")]),
                rows: rows(&[(ALICE, MAIL, "a-mail"), (BOB, BANK, "b-bank")]),
                ..device()
            },
            steps(&[
                "the door of shop is asked to take its cookie away: 200",
                "the node is asked to retire a-shop",
                "the token kept for alice at shop is dropped",
            ])
        )
    );
}

/// THE FAULT: the plugin stopped (it was an `unwrap`), after the token had
/// been retired; or THE ROW DELETED ALTHOUGH THE COOKIE WAS NOT CLEARED.
#[test]
fn a_cookie_door_that_is_not_reached_is_an_error_and_the_session_is_as_it_was() {
    assert_eq!(
        clear_session(played(&[(SHOP, Door::NotReached)])),
        nothing_changed(
            NOT_REACHED,
            &["the door of shop is asked to take its cookie away: no answer"]
        )
    );
}

/// THE FAULT: any answer of the door taken for a cookie that is gone: the
/// row deleted, and the token retired, with the cookie still at the app's
/// host.
#[test]
fn an_answer_that_is_not_2xx_is_an_error_in_words_and_the_session_is_as_it_was() {
    let said = |status: u32| clear_session(played(&[(SHOP, Door::Says(status))]));
    let not_ended = |status: u32| {
        nothing_changed(
            &format!(
                "The session of shop was not ended: its host answered {status}. Nothing was changed."
            ),
            &[format!("the door of shop is asked to take its cookie away: {status}").as_str()],
        )
    };
    assert_eq!(
        [199, 300, 400, 403, 404, 502].map(said),
        [199, 300, 400, 403, 404, 502].map(not_ended)
    );
}

/// THE FAULT: only a 200 taken for a cookie that is gone: the cookie gone,
/// and the token neither retired nor dropped.
#[test]
fn any_2xx_is_a_cookie_that_is_gone() {
    let said = |status: u32| {
        let (answer, world, _) = clear_session(played(&[(SHOP, Door::Says(status))]));
        (answer, world)
    };
    let gone = || {
        (
            Ok::<(), String>(()),
            World {
                cookies: pairs(&[(MAIL, "a-mail"), (BANK, "b-bank")]),
                rows: rows(&[(ALICE, MAIL, "a-mail"), (BOB, BANK, "b-bank")]),
                ..device()
            },
        )
    };
    assert_eq!([200, 204, 299].map(said), [gone(), gone(), gone()]);
}

/// THE FAULT: a session with no token kept taken for one that cannot be
/// ended (its cookie left), or a token made up to retire.
#[test]
fn with_no_token_kept_the_cookie_is_taken_away_and_nothing_is_retired() {
    let mut no_row = played(&[]);
    no_row
        .world
        .rows
        .remove(&(ALICE.to_string(), SHOP.to_string()));
    assert_eq!(
        clear_session(no_row),
        (
            Ok(()),
            World {
                cookies: pairs(&[(MAIL, "a-mail"), (BANK, "b-bank")]),
                rows: rows(&[(ALICE, MAIL, "a-mail"), (BOB, BANK, "b-bank")]),
                ..device()
            },
            steps(&["the door of shop is asked to take its cookie away: 200"])
        )
    );
}

// ---------------------------------------------------------------------------
// `logout` (host:login/api), `logout-for` and `logout` (host:login/admin)
// ---------------------------------------------------------------------------

fn log_out(mut played: Played, app: &str) -> After {
    let answer = sign_out::logout(&mut played, app);
    after(answer, played)
}

/// THE FAULT: the app recorded as left before its cookie was asked for; or
/// its user left in place after the cookie is gone (the app shown as logged
/// in, with no session at its host).
#[test]
fn logging_out_takes_the_cookie_away_and_then_nobody_is_logged_in_to_the_app() {
    assert_eq!(
        log_out(played(&[]), SHOP),
        (
            Ok(()),
            out_of_the_shop(),
            steps(&[
                "the door of shop is asked to take its cookie away: 200",
                "the node is asked to retire a-shop",
                "the token kept for alice at shop is dropped",
                "nobody is logged in to shop",
            ])
        )
    );
}

/// THE FAULT: the app recorded as left with its cookie still at its host
/// (the next request of the app is the account's, and nothing here says
/// so); or the failure passed over (it had no `result` to be said with).
#[test]
fn a_log_out_whose_cookie_door_is_not_reached_is_an_error_and_changes_nothing() {
    assert_eq!(
        log_out(played(&[(SHOP, Door::NotReached)]), SHOP),
        nothing_changed(
            NOT_REACHED,
            &["the door of shop is asked to take its cookie away: no answer"]
        )
    );
}

/// THE FAULT: a door asked, or a record written, for an app nobody is
/// logged in to.
#[test]
fn logging_out_of_an_app_nobody_is_logged_in_to_asks_nothing() {
    assert_eq!(log_out(played(&[]), HOST), (Ok(()), device(), steps(&[])));
}

// ---------------------------------------------------------------------------
// `disconnect` (host:login/api and host:login/admin)
// ---------------------------------------------------------------------------

fn disconnect(mut played: Played, app: &str) -> After {
    let answer = sign_out::disconnect(&mut played, ALICE, app);
    after(answer, played)
}

/// THE FAULT: the account disconnected and left logged in; or logged out
/// and left connected.
#[test]
fn disconnecting_the_account_that_is_logged_in_logs_it_out_first() {
    assert_eq!(
        disconnect(played(&[]), SHOP),
        (
            Ok(()),
            World {
                connected: sets(&[
                    (SHOP, &[BOB]),
                    (MAIL, &[ALICE]),
                    (BANK, &[ALICE, BOB]),
                    (HOST, &[ALICE, BOB]),
                ]),
                ..out_of_the_shop()
            },
            steps(&[
                "the door of shop is asked to take its cookie away: 200",
                "the node is asked to retire a-shop",
                "the token kept for alice at shop is dropped",
                "nobody is logged in to shop",
                "alice is disconnected from shop",
            ])
        )
    );
}

/// THE FAULT: the app recorded as left before its cookie was asked for (it
/// was `revoke-login` first); or the account disconnected from an app whose
/// cookie is still its own.
#[test]
fn a_disconnect_whose_cookie_door_is_not_reached_is_an_error_and_changes_nothing() {
    assert_eq!(
        disconnect(played(&[(SHOP, Door::NotReached)]), SHOP),
        nothing_changed(
            NOT_REACHED,
            &["the door of shop is asked to take its cookie away: no answer"]
        )
    );
}

/// THE FAULT: the session of WHOEVER is logged in to the app ended by the
/// disconnect of another account.
#[test]
fn disconnecting_an_account_that_is_not_the_one_logged_in_leaves_the_session_alone() {
    assert_eq!(
        disconnect(played(&[]), BANK),
        (
            Ok(()),
            World {
                connected: sets(&[
                    (SHOP, &[ALICE, BOB]),
                    (MAIL, &[ALICE]),
                    (BANK, &[BOB]),
                    (HOST, &[ALICE, BOB]),
                ]),
                ..device()
            },
            steps(&["alice is disconnected from bank"])
        )
    );
}

// ---------------------------------------------------------------------------
// `forget-account` (host:login/admin)
// ---------------------------------------------------------------------------

fn forget(played: &mut Played, account: &str) -> After {
    played.done.clear();
    let answer = sign_out::forget_account(played, account, HOST);
    (answer, played.world.clone(), played.done.clone())
}

/// THE FAULT: an app left out; or the key deleted before the account is out
/// of its apps; or the account still known with its key gone.
#[test]
fn forgetting_an_account_leaves_every_app_then_the_device_and_deletes_its_key_last() {
    assert_eq!(
        forget(&mut played(&[]), ALICE),
        (
            Ok(()),
            alice_gone(&[], &[BOB]),
            steps(&[
                "the door of shop is asked to take its cookie away: 200",
                "the node is asked to retire a-shop",
                "the token kept for alice at shop is dropped",
                "nobody is logged in to shop",
                "alice is disconnected from shop",
                "shop is no app of alice any more",
                "the door of mail is asked to take its cookie away: 200",
                "the node is asked to retire a-mail",
                "the token kept for alice at mail is dropped",
                "nobody is logged in to mail",
                "alice is disconnected from mail",
                "mail is no app of alice any more",
                "alice is disconnected from bank",
                "bank is no app of alice any more",
                "alice is disconnected from host",
                "the key of alice is deleted",
            ])
        )
    );
}

/// THE DEVICE AFTER A FORGETTING THAT STOPPED AT THE MAIL: alice is out of
/// the shop and it is no app of hers; the mail and the bank are as they
/// were; she is still known here, and HER KEY IS STILL THERE.
fn stopped_at_the_mail() -> World {
    World {
        connected: sets(&[
            (SHOP, &[BOB]),
            (MAIL, &[ALICE]),
            (BANK, &[ALICE, BOB]),
            (HOST, &[ALICE, BOB]),
        ]),
        apps: lists(&[(ALICE, &[BANK, MAIL]), (BOB, &[SHOP, BANK])]),
        ..out_of_the_shop()
    }
}

/// THE FAULT: the forgetting going on past the app that could not be left
/// (the account out of the bank, and no longer known, with the mail's cookie
/// still its own); or THE KEY DELETED ANYWAY (the account's sessions that
/// are left can no longer be ended by it, nor anything signed as it).
#[test]
fn a_forgetting_stops_at_the_first_app_that_cannot_be_left_and_keeps_the_account_and_its_key() {
    assert_eq!(
        forget(&mut played(&[(MAIL, Door::NotReached)]), ALICE),
        (
            Err(NOT_REACHED.to_string()),
            stopped_at_the_mail(),
            steps(&[
                "the door of shop is asked to take its cookie away: 200",
                "the node is asked to retire a-shop",
                "the token kept for alice at shop is dropped",
                "nobody is logged in to shop",
                "alice is disconnected from shop",
                "shop is no app of alice any more",
                "the door of mail is asked to take its cookie away: no answer",
            ])
        )
    );
}

/// THE FAULT: a forgetting that stopped left in a state the same call
/// cannot finish from (an app asked again that was left, or the account no
/// longer known so that the second call does nothing).
#[test]
fn the_forgetting_made_again_goes_on_from_where_it_stopped_and_finishes() {
    let mut played = played(&[(MAIL, Door::NotReached)]);
    // (What the first call answers and leaves: the test above.)
    let _ = forget(&mut played, ALICE);
    played.doors.clear();
    assert_eq!(
        forget(&mut played, ALICE),
        (
            Ok(()),
            alice_gone(&[], &[BOB]),
            steps(&[
                "alice is disconnected from bank",
                "bank is no app of alice any more",
                "the door of mail is asked to take its cookie away: 200",
                "the node is asked to retire a-mail",
                "the token kept for alice at mail is dropped",
                "nobody is logged in to mail",
                "alice is disconnected from mail",
                "mail is no app of alice any more",
                "alice is disconnected from host",
                "the key of alice is deleted",
            ])
        )
    );
}

/// THE FAULT: something done for an account this device does not know (a
/// key deleted that another holder of the name put there).
#[test]
fn forgetting_an_account_that_is_not_known_here_does_nothing() {
    assert_eq!(
        forget(&mut played(&[]), CAROL),
        (Ok(()), device(), steps(&[]))
    );
}

// ---------------------------------------------------------------------------
// The login prompt's `remove-account`
// ---------------------------------------------------------------------------

fn remove(played: &mut Played) -> After {
    played.done.clear();
    let answer = remove_account::remove_account(played, ALICE, HOST);
    (answer, played.world.clone(), played.done.clone())
}

/// THE FAULT: an app left out, or the account still known to the device.
/// (No key is deleted by this call, and the account's list of apps is not
/// touched: as it was.)
#[test]
fn removing_an_account_disconnects_it_from_every_app_and_then_from_the_device() {
    assert_eq!(
        remove(&mut played(&[])),
        (
            Ok(()),
            alice_gone(&[SHOP, MAIL, BANK], &[ALICE, BOB]),
            steps(&[
                "the door of shop is asked to take its cookie away: 200",
                "the node is asked to retire a-shop",
                "the token kept for alice at shop is dropped",
                "nobody is logged in to shop",
                "alice is disconnected from shop",
                "the door of mail is asked to take its cookie away: 200",
                "the node is asked to retire a-mail",
                "the token kept for alice at mail is dropped",
                "nobody is logged in to mail",
                "alice is disconnected from mail",
                "alice is disconnected from bank",
                "alice is disconnected from host",
            ])
        )
    );
}

/// THE FAULT: the removal going on past the app that could not be left: the
/// account no longer known to the device (so no longer listed to be removed
/// again) with the mail's cookie still its own.
#[test]
fn a_removal_stops_at_the_first_app_that_cannot_be_left_and_the_account_stays_known() {
    assert_eq!(
        remove(&mut played(&[(MAIL, Door::NotReached)])),
        (
            Err(NOT_REACHED.to_string()),
            World {
                connected: sets(&[
                    (SHOP, &[BOB]),
                    (MAIL, &[ALICE]),
                    (BANK, &[ALICE, BOB]),
                    (HOST, &[ALICE, BOB]),
                ]),
                ..out_of_the_shop()
            },
            steps(&[
                "the door of shop is asked to take its cookie away: 200",
                "the node is asked to retire a-shop",
                "the token kept for alice at shop is dropped",
                "nobody is logged in to shop",
                "alice is disconnected from shop",
                "the door of mail is asked to take its cookie away: no answer",
            ])
        )
    );
}

/// THE FAULT: a removal that stopped left in a state the same call cannot
/// finish from (the shop's door asked again for a session that is gone).
#[test]
fn the_removal_made_again_goes_on_from_where_it_stopped_and_finishes() {
    let mut played = played(&[(MAIL, Door::NotReached)]);
    // (What the first call answers and leaves: the test above.)
    let _ = remove(&mut played);
    played.doors.clear();
    assert_eq!(
        remove(&mut played),
        (
            Ok(()),
            alice_gone(&[SHOP, MAIL, BANK], &[ALICE, BOB]),
            steps(&[
                "alice is disconnected from shop",
                "the door of mail is asked to take its cookie away: 200",
                "the node is asked to retire a-mail",
                "the token kept for alice at mail is dropped",
                "nobody is logged in to mail",
                "alice is disconnected from mail",
                "alice is disconnected from bank",
                "alice is disconnected from host",
            ])
        )
    );
}
