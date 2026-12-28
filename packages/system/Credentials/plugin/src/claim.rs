//! WHAT A CLAIM FOR A CREDENTIAL'S KEY NAMES AS ITS CHECKER
//! (doc/consensus/claims-build.md, 3.4, the second row).
//!
//! A claim names the code that checks its proof by the whole hash of that
//! code: 32 bytes. No auth service stores a credential's key with the hash
//! of a checker (a credential is kept as the hash of its key), so the
//! claim names the hash of the code that the DEFAULT checker account of
//! the key's type holds NOW: that account's entry in the node's list of
//! checkers (`GET /common/checkers`), read each time a claim is made.
//!
//! It is never the checker account's number, never a constant, never a
//! part of the hash and never bytes that somebody hands in: a claim under
//! anything else does not count for the key.
//!
//! Nothing here asks anything. The list is read in `lib.rs`, by one
//! function; the rule itself is the library's (`psibase::Checkers::for_key`).

use psibase::{Checkers, Checksum256};

/// The hash a claim for `key` names, by `checkers` (the node's list, as the
/// library read it); or why no claim can be made, in words. `key` is the
/// DER bytes of a SubjectPublicKeyInfo.
pub fn checker_of(checkers: &Checkers, key: &[u8]) -> Result<Checksum256, String> {
    checkers.for_key(key).map_err(|why| why.to_string())
}
