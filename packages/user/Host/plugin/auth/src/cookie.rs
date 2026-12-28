//! AN APP'S SESSION COOKIE, AND THE TOKEN KEPT FOR IT (`set-session`,
//! `clear-session`, `forget-passed-over`).
//!
//! `set-session` asks the app's host to make a token its session cookie
//! (`/common/set-host-cookie`) and keeps the token for the app's later
//! requests. THE NODE DECIDES WHETHER THE TOKEN IS A SESSION, and what it
//! answers is read:
//!
//! - 2xx: the cookie is set. The token is kept, and the answer is `true`.
//! - 403: THE TOKEN IS NO SESSION of this network (it ran out, it was
//!   retired, or the node no longer takes it). No cookie was set. Where the
//!   row kept for the user and the app holds that very token, the row is
//!   deleted: it opens nothing. It is not retired at the node, which has
//!   just said that it is no session. The answer is `false`, and the caller
//!   signs in anew (host:login).
//! - any other status, and a request that was not answered: an error, in
//!   words. Nothing is kept and nothing is deleted: nothing was learned
//!   about the token.
//!
//! (The answer was not read at all once. A token the node refused was kept
//! as if its cookie had been set, and the caller went on to record a log-in
//! that no request of the app's bore out; a request that was not answered
//! stopped the plugin.)
//!
//! (The door has another 403, for a request that does not come from the
//! supervisor's origin. This plugin's requests always do.)
//!
//! `forget-passed-over` is that 403's own code (`give_up`) with NO DOOR
//! ASKED: the node has said elsewhere that a token is no session, by
//! answering a request sent under it as nobody's, with its sign for that
//! (gofractally/psibase#3440). Where the row kept for the user and the app
//! holds that very token, the row is deleted and the answer is `true`; where
//! it holds another, or there is none, nothing changes and the answer is
//! `false`. The node is asked nothing (the token is not retired: it is no
//! session), and no cookie is set or taken away. `set-session`'s 403 calls
//! the same function, so a refused token's row is dropped in one place.
//!
//! `clear-session` asks the app's host to take its session cookie away, at
//! the same door. THE COOKIE GOES FIRST, and only a 2xx is a cookie that is
//! gone: then the token kept for the user and the app is retired at the node
//! and its row is deleted. Any other status, and a request that was not
//! answered, is an error in words, and NOTHING is changed: the token is not
//! retired and its row stays, so that the same call made again can still do
//! all of it.
//!
//! (The token was retired first once, and the row deleted whatever the door
//! had answered: a sign-out whose cookie was still at the app's host left
//! nothing here to say so. A request that was not answered stopped the
//! plugin, after the token had been retired.)
//!
//! This file names nothing else of the plugin: what it asks of the
//! supervisor and of the plugin's store is the trait `Node`, and for
//! `clear-session` the trait `Clearing` besides. So it is under tests on the
//! build machine's own target (host:login's tests/kept_token.rs, with the
//! log-in that calls it, and tests/sign_out.rs, with the sign-outs), where a
//! played node answers; the rest of the plugin is built for wasm only.

/// How long an app's session cookie is to last: thirty days, in seconds.
pub const COOKIE_MAX_AGE: u64 = 30 * 24 * 60 * 60;
/// The door of an app's host that sets one of the host's cookies.
pub const SET_HOST_COOKIE_PATH: &str = "/common/set-host-cookie";
/// What that door answers for a token that is no session of this network.
pub const NOT_A_SESSION: u32 = 403;

/// What this file asks of the supervisor and of the plugin's store.
pub trait Node {
    /// A failure, in words.
    type Failed;

    /// The address of `app`'s own host.
    fn app_url(&mut self, app: &str) -> String;
    /// A POST of `json` to `uri`, with the browser's credentials: the status
    /// the node answered with. An error: no answer was read (the request
    /// could not be made, or the node's run of it failed).
    fn post(&mut self, uri: &str, json: &str) -> Result<u32, Self::Failed>;
    /// The token kept for `user` at `app`.
    fn kept(&mut self, user: &str, app: &str) -> Option<String>;
    /// `token` is kept for `user` at `app`, in place of any other.
    fn keep(&mut self, user: &str, app: &str, token: &str);
    /// Nothing is kept for `user` at `app` any more.
    fn forget(&mut self, user: &str, app: &str);
    /// The error for: the cookie door answered with a status that neither
    /// set the cookie nor said that the token is no session. `words`:
    /// `not_set_words`.
    fn not_set(&mut self, words: String) -> Self::Failed;
}

/// What `clear-session` asks beyond that.
pub trait Clearing: Node {
    /// The node is asked to retire `token`: from then on it is refused
    /// wherever it is presented. Nothing is learned from the answer.
    fn retire(&mut self, token: &str);
    /// The error for: the cookie door answered with a status that did not
    /// take the cookie away. `words`: `not_cleared_words`.
    fn not_cleared(&mut self, words: String) -> Self::Failed;
}

/// What `set-session` says where the cookie door of `app` answered `status`.
pub fn not_set_words(app: &str, status: u32) -> String {
    format!("The session of {app} was not set: its host answered {status}.")
}

/// What `clear-session` says where the cookie door of `app` answered
/// `status`.
pub fn not_cleared_words(app: &str, status: u32) -> String {
    format!("The session of {app} was not ended: its host answered {status}. Nothing was changed.")
}

/// The request that makes `value` the session cookie of the host at
/// `app_url` for `max_age` seconds: its address and its body.
pub fn session_cookie(app_url: &str, value: &str, max_age: u64) -> (String, String) {
    (
        format!(
            "{}/{}",
            app_url,
            SET_HOST_COOKIE_PATH.trim_start_matches('/')
        ),
        format!(
            r#"{{"name": "SESSION", "value": "{}", "maxAge": {}, "httpOnly": true}}"#,
            value, max_age
        ),
    )
}

/// `set-session`. `true`: the node set `token` as the session cookie of
/// `app`, and it is the token kept for `user` there. `false`: the node says
/// that `token` is no session; no cookie was set, and the row that held that
/// very token is deleted. An error: neither is known, and nothing changed.
pub fn set_session<N: Node>(
    node: &mut N,
    user: &str,
    app: &str,
    token: &str,
) -> Result<bool, N::Failed> {
    let (uri, body) = session_cookie(&node.app_url(app), token, COOKIE_MAX_AGE);
    match node.post(&uri, &body)? {
        200..=299 => {
            node.keep(user, app, token);
            Ok(true)
        }
        NOT_A_SESSION => {
            give_up(node, user, app, token);
            Ok(false)
        }
        status => Err(node.not_set(not_set_words(app, status))),
    }
}

/// `forget-passed-over`, and what `set-session` does with a token the cookie
/// door refused. `true`: the row kept for `user` at `app` held that very
/// `token`, and is deleted. `false`: it holds another token, or there is
/// none; nothing changed.
pub fn give_up<N: Node>(node: &mut N, user: &str, app: &str, token: &str) -> bool {
    if node.kept(user, app).as_deref() == Some(token) {
        node.forget(user, app);
        true
    } else {
        false
    }
}

/// `clear-session`. `Ok`: the host of `app` has no session cookie any more,
/// the token kept for `user` there was retired and its row is deleted. An
/// error: the cookie may still be there, and nothing changed.
pub fn clear_session<N: Clearing>(node: &mut N, user: &str, app: &str) -> Result<(), N::Failed> {
    let (uri, body) = session_cookie(&node.app_url(app), "", 0);
    match node.post(&uri, &body)? {
        200..=299 => {
            // The token this app held for the user is given up, not only
            // dropped.
            if let Some(token) = node.kept(user, app) {
                node.retire(&token);
                node.forget(user, app);
            }
            Ok(())
        }
        status => Err(node.not_cleared(not_cleared_words(app, status))),
    }
}
