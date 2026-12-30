//! WHAT A READ OF ONE INVITE CAME TO, from what the post of its query came
//! back with.
//!
//! The plugin asks its own query service for an invite (`inviteById`)
//! through the host's `post-graphql-get-json`. Three things can come back,
//! and they are three:
//!
//! - the invite;
//! - the service's answer that THERE IS NONE (`inviteById` is null);
//! - NO ANSWER: the request failed, the node answered with a status that is
//!   not 2xx, the query was refused, or what came is not an answer to this
//!   query.
//!
//! The third was taken for the second wherever its body could be parsed: an
//! invite that could not be read was "no longer valid or expired", and the
//! invitation was dropped on this device. And where the host said it as a
//! failure, the plugin stopped on an `unwrap`. It is neither: it is a
//! failure, in the words it failed with, which the plugin says in its own
//! error (`QueryError`).
//!
//! This file names nothing else of the plugin, so that it is under a test on
//! the build machine's own target (tests/read.rs): the rest of the plugin is
//! built for wasm only.

use serde::de::DeserializeOwned;
use serde_json::Value;

/// Why an invite was not read: the words, for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotRead(pub String);

/// The invite an answer holds. `answer`: the JSON text the host handed back
/// for the query of one invite, or the words the post failed with.
///
/// `Ok(None)` ONLY WHERE THE SERVICE SAYS SO: the answer has `data`, and in
/// it `inviteById`, which is null. Everything else that is not the invite is
/// `Err`: a post that failed (its words, as they came), text that is no
/// JSON, an answer without `data` or without `inviteById` in it (a node's
/// refusal is JSON too, and has neither), an invite that does not read as
/// `T`.
pub fn invite_of<T: DeserializeOwned>(
    answer: Result<String, String>,
) -> Result<Option<T>, NotRead> {
    let not_an_answer = |why: String| {
        NotRead(format!(
            "the answer to the invite's query cannot be read: {why}"
        ))
    };
    let json = answer.map_err(NotRead)?;
    let value: Value = serde_json::from_str(&json).map_err(|e| not_an_answer(e.to_string()))?;
    let invite = value
        .get("data")
        .ok_or_else(|| not_an_answer("it has no `data`".to_string()))?
        .get("inviteById")
        .ok_or_else(|| not_an_answer("its `data` has no `inviteById`".to_string()))?;
    if invite.is_null() {
        return Ok(None);
    }
    serde_json::from_value(invite.clone())
        .map(Some)
        .map_err(|e| not_an_answer(e.to_string()))
}
