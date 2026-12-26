//! THE ONE READER OF A NODE'S LIST OF KEY CHECKERS: what a node answers
//! `GET /common/checkers` (doc/consensus/claims-build.md, 3.4;
//! gofractally/psibase#3275).
//!
//! A transaction's claim names the code that checks its proof by the id of
//! that code, 8 bytes. The node lists which checker account holds which
//! code now: 16 bytes for each entry (the account's number, least
//! significant byte first, then the id), nothing before, between or after.
//! The answer is taken whole or refused whole.
//!
//! Every reader of those bytes is this function, and every reader is held
//! to one file of cases, doc/consensus/vectors/checkers.json:
//! `psibase::Checkers::of_bytes` wraps it for the library's own types, and
//! a client plugin, which links no chain crate, calls it as it is. That is
//! why this crate has NO DEPENDENCIES: an account is its number (`u64`)
//! here, and whoever words a refusal says how a number is written as a
//! name ([`NotCheckers::words`]).

/// One entry of the list: a checker account of this chain, by its number,
/// and the id of the code it holds now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub account: u64,
    pub code_id: [u8; 8],
}

/// Why bytes are not an answer of `GET /common/checkers` ([`of_bytes`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotCheckers {
    /// Their size is no whole number of 16-byte entries.
    Size { bytes: usize },
    /// An entry's id is 8 zero bytes, which name no code.
    NoCode { account: u64 },
    /// An account is there twice, so which code it holds cannot be said.
    Twice { account: u64 },
}

impl NotCheckers {
    /// The refusal in words: the one text of each, whoever says it. An
    /// account is written as `name` writes its number (this crate knows no
    /// names).
    pub fn words<N: core::fmt::Display>(&self, name: impl Fn(u64) -> N) -> String {
        match self {
            NotCheckers::Size { bytes } => {
                format!("its {bytes} bytes are no whole number of 16-byte entries")
            }
            NotCheckers::NoCode { account } => format!(
                "the id it gives `{}` is 8 zero bytes, which name no code",
                name(*account)
            ),
            NotCheckers::Twice { account } => format!("it lists `{}` twice", name(*account)),
        }
    }
}

/// The list the body of a node's answer gives, in the node's order, or why
/// it gives none.
///
/// An account the reader does not know is kept as it is and never looked
/// up. Two accounts may hold the same code. The empty list is a valid
/// answer: the chain has no checker of keys.
pub fn of_bytes(bytes: &[u8]) -> Result<Vec<Entry>, NotCheckers> {
    if bytes.len() % 16 != 0 {
        return Err(NotCheckers::Size { bytes: bytes.len() });
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut entries = Vec::with_capacity(bytes.len() / 16);
    for entry in bytes.chunks_exact(16) {
        let (account, code_id) = entry.split_at(8);
        let account = u64::from_le_bytes(account.try_into().unwrap());
        let code_id: [u8; 8] = code_id.try_into().unwrap();
        if code_id == [0; 8] {
            return Err(NotCheckers::NoCode { account });
        }
        if !seen.insert(account) {
            return Err(NotCheckers::Twice { account });
        }
        entries.push(Entry { account, code_id });
    }
    Ok(entries)
}
