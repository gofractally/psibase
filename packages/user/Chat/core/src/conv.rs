//! Conversation ids.

use crate::label::{digest, Label};
use crate::wire::Account;
use crate::Id;

/// The first 16 bytes of a digest: an id.
pub(crate) fn first16(hash: [u8; 32]) -> Id {
    let mut out = [0u8; 16];
    out.copy_from_slice(&hash[..16]);
    out
}

/// The conversation of two accounts (or of one with itself): the first 16
/// bytes of SHA-256("psibase chat/1/dm" | min | max), accounts as u64 LE.
pub fn dm(a: Account, b: Account) -> Id {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.min(b).to_le_bytes());
    bytes[8..].copy_from_slice(&a.max(b).to_le_bytes());
    first16(digest(Label::Dm, &bytes))
}

/// The id of a group: the first 16 bytes of
/// SHA-256("psibase chat/1/group" | creator as u64 LE | salt), the salt 16
/// random bytes the creator chose. Derived, so that no group's id can be
/// the id of a 1:1 conversation.
pub fn group(creator: Account, salt: &[u8; 16]) -> Id {
    let mut bytes = [0u8; 24];
    bytes[..8].copy_from_slice(&creator.to_le_bytes());
    bytes[8..].copy_from_slice(salt);
    first16(digest(Label::Group, &bytes))
}
