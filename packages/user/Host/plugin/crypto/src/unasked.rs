//! WHO IS LET THROUGH UNASKED, function by function.
//!
//! A caller named in a list here gets the function with no question to the
//! person and with no permission kept: the permissions plugin lets a listed
//! caller through before it looks at anything else. For every other caller
//! the person is asked, or the call is refused.
//!
//! THE RULE: a list names only accounts made by a package this package
//! depends on. An account no package makes is anybody's to register, and
//! whoever holds its name would be let through.
//!
//! This file names nothing else of the plugin, so it is under a test on the
//! build machine's own target (tests/unasked.rs); the rest of the plugin is
//! built for wasm only.

/// `sign`: a digest is signed with a key the vault keeps on this device.
/// `transact` signs for the claims of a transaction, `auth-sig` for the
/// account that sends it. (Packages Transact and AuthSig.)
pub fn sign() -> Vec<String> {
    named(&["transact", "auth-sig"])
}

/// `import-key`: a private key is handed to the vault to keep. `auth-sig`
/// keeps the key an account's holder brought to this device. (Package
/// AuthSig.)
pub fn import_key() -> Vec<String> {
    named(&["auth-sig"])
}

fn named(accounts: &[&str]) -> Vec<String> {
    accounts.iter().map(|account| account.to_string()).collect()
}
