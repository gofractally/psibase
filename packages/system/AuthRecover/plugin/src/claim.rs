//! WHAT A CLAIM FOR A KEY UNDER `auth-recover` NAMES AS ITS CHECKER
//! (doc/consensus/claims-build.md, 3.4, the second row).
//!
//! A claim names the code that checks its proof by the id of that code: 8
//! bytes. `auth-recover` stores its keys (the account's key, a key being
//! set, the recovery key) WITHOUT an id of their own, so a claim for one
//! names the id of the code that the DEFAULT checker account of the key's
//! type holds NOW: that account's entry in the node's list of checkers
//! (`GET /common/checkers`), read each time a claim is made.
//!
//! It is never the checker account's number, never a constant, and never
//! an id that somebody hands in: a claim under any other id does not count
//! for the key.
//!
//! Nothing here asks anything. The list is read in `helpers.rs`, by one
//! function; the rule itself is the library's (`psibase::Checkers::for_key`).

use psibase::{Checkers, CodeId};

/// The id a claim for `key` names, by `checkers` (the node's list, as the
/// library read it); or why no claim can be made, in words. `key` is the
/// DER bytes of a SubjectPublicKeyInfo.
pub fn checker_of(checkers: &Checkers, key: &[u8]) -> Result<CodeId, String> {
    checkers.for_key(key).map_err(|why| why.to_string())
}
