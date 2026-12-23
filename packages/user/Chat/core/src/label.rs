//! THE LABELS of this crate's digests, in one table.
//!
//! A labelled digest is SHA-256 of the label and then the bytes, with
//! nothing between. So NO LABEL MAY BEGIN ANOTHER: where one did, bytes
//! hashed under the shorter could be the very bytes hashed under the
//! longer, and a signature over the one would be a signature over the
//! other. Every labelled digest of the crate takes its label from
//! [`Label`], through [`digest`]. A test holds the table to the rule, and
//! a known answer for each entry holds each digest to its own label
//! (`tests/label.rs`).
//!
//! The texts are in use (they are inside signatures, ids and keys that
//! devices hold): an entry is added, never changed.
//!
//! Not here: a hash with no label (`crate::keys::sha256`: a content's
//! hash, or what binds a header), and what HKDF is told (`info`), which is
//! no digest.

use sha2::{Digest, Sha256};

macro_rules! labels {
    ($($(#[$doc:meta])* $name:ident = $text:literal,)*) => {
        /// A label of the table.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Label {
            $($(#[$doc])* $name,)*
        }

        impl Label {
            /// Every label there is.
            pub const ALL: &[Label] = &[$(Label::$name,)*];

            /// Its bytes: what the digest begins with.
            pub const fn bytes(self) -> &'static [u8] {
                match self {
                    $(Label::$name => $text,)*
                }
            }
        }
    };
}

labels! {
    /// A direct channel's `Hello` (`crate::hello`).
    Hello = b"psibase chat/1/hello",
    /// The `Proof` that answers one.
    Proof = b"psibase chat/1/proof",
    /// A call bound to its DTLS session.
    CallBind = b"psibase chat/1/callbind",
    /// An operation of a group's signed log (`crate::group`).
    Op = b"psibase chat/1/op",
    /// A sealed message, as its sender signs it (`crate::seal`).
    Sealed = b"psibase chat/1/sealed",
    /// What a sealed message's ephemeral key, content key and nonce are
    /// drawn with: the message, beside the caller's random bytes.
    SealRandom = b"psibase chat/1/seal-random",
    /// The id of the conversation of two accounts (`crate::conv`).
    Dm = b"psibase chat/1/dm",
    /// A group's id.
    Group = b"psibase chat/1/group",
    /// A state entry's id, and a state's snapshot (`crate::state`).
    State = b"psibase chat/1/state",
    /// A `Knock` (`crate::clear`).
    Knock = b"psibase chat/1/knock",
    /// The `Welcome` that answers one.
    Welcome = b"psibase chat/1/welcome",
    /// A line of a public room.
    RoomLine = b"psibase chat/1/room-line",
    /// A note on a message of a public room.
    RoomNote = b"psibase chat/1/room-note",
}

/// SHA-256 of the label and then the bytes.
pub fn digest(label: Label, bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(label.bytes());
    h.update(bytes);
    h.finalize().into()
}
