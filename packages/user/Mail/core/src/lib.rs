//! ChainMail's core: every wire and stored format (pssz, by psio's
//! derives), sealing over the keys traits, threads, the marks, rules,
//! search and attachment blocks.
//!
//! Nothing here touches a host, a chain, a clock or a source of
//! randomness: a caller passes the time and the random bytes, and the
//! private side of every key operation (opening a box, signing) is done
//! elsewhere (the vault) and its result passed in. So the same code is
//! tested natively and linked by the client plugin.

pub mod addr;
pub mod blocks;
pub mod keys;
pub mod markdown;
pub mod marks;
pub mod pack;
pub mod rules;
pub mod schema;
pub mod seal;
pub mod search;
pub mod thread;
pub mod wire;

pub use wire::{Cid, Id};

/// The app's account: the name its keys are derived for and its messages are labelled with.
pub const SERVICE: &str = "mail";

pub fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for part in parts {
        hash.update(part);
    }
    hash.finalize().into()
}

pub fn hex(bytes: &[u8]) -> String {
    psio::hex::to_hex_lower(bytes)
}

pub fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    psio::hex::from_hex(text).ok()?.try_into().ok()
}
