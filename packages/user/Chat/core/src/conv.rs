//! Conversation ids.

use crate::wire::Account;
use crate::Id;
use sha2::{Digest, Sha256};

pub const DOMAIN_DM: &[u8] = b"psibase chat/1/dm";
pub const DOMAIN_GROUP: &[u8] = b"psibase chat/1/group";

fn first16(hash: [u8; 32]) -> Id {
    let mut out = [0u8; 16];
    out.copy_from_slice(&hash[..16]);
    out
}

/// The conversation of two accounts (or of one with itself): the first 16
/// bytes of SHA-256("psibase chat/1/dm" | min | max), accounts as u64 LE.
pub fn dm(a: Account, b: Account) -> Id {
    let mut h = Sha256::new();
    h.update(DOMAIN_DM);
    h.update(a.min(b).to_le_bytes());
    h.update(a.max(b).to_le_bytes());
    first16(h.finalize().into())
}

/// The id of a group: the first 16 bytes of
/// SHA-256("psibase chat/1/group" | creator as u64 LE | salt), the salt 16
/// random bytes the creator chose. Derived, so that no group's id can be
/// the id of a 1:1 conversation.
pub fn group(creator: Account, salt: &[u8; 16]) -> Id {
    let mut h = Sha256::new();
    h.update(DOMAIN_GROUP);
    h.update(creator.to_le_bytes());
    h.update(salt);
    first16(h.finalize().into())
}
