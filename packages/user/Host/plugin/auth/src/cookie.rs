//! AN APP'S SESSION COOKIE, AND THE TOKEN KEPT FOR IT (`set-session`).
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
//! This file names nothing else of the plugin: what it asks of the
//! supervisor and of the plugin's store is the trait `Node`. So it is under
//! a test on the build machine's own target (host:login's
//! tests/kept_token.rs, with the log-in that calls it), where a played node
//! answers; the rest of the plugin is built for wasm only.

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

/// What `set-session` says where the cookie door of `app` answered `status`.
pub fn not_set_words(app: &str, status: u32) -> String {
    format!("The session of {app} was not set: its host answered {status}.")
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
            if node.kept(user, app).as_deref() == Some(token) {
                node.forget(user, app);
            }
            Ok(false)
        }
        status => Err(node.not_set(not_set_words(app, status))),
    }
}
