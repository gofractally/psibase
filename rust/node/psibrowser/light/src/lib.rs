//! The light mode of psibrowser (`../LIGHT.md`): a verifying fetcher in
//! place of a node.
//!
//! * [`chain`]: the producers' line from the chain id, that a block is
//!   final, that an event is in it. The rules are `relay-core`'s; the
//!   signatures are checked in [`sig`].
//! * [`content`], [`store`]: folders and files under their content ids,
//!   fetched from a [`content::Source`], hashed, kept.
//! * [`site`]: what a request to an app's address gets from its verified
//!   folder.
//! * [`provider`]: the node the unverified rest is asked of.
//! * [`serve`]: the loopback listener the window (or a tool) talks to.

pub mod chain;
pub mod content;
pub mod provider;
pub mod serve;
pub mod sig;
pub mod site;
pub mod store;

/// Why something was not served. The text is for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for Refused {
    fn from(text: String) -> Refused {
        Refused(text)
    }
}

impl From<&str> for Refused {
    fn from(text: &str) -> Refused {
        Refused(text.to_string())
    }
}

pub fn hex(bytes: &[u8]) -> String {
    merkle_core::hex(bytes)
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    merkle_core::unhex(text)
}

pub fn unhex32(text: &str) -> Option<[u8; 32]> {
    unhex(text)?.try_into().ok()
}
