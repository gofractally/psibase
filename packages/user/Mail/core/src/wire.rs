//! Every format of ChainMail that crosses a wire or is kept: pssz, by
//! psio's derives. Each variable-length field has a stated maximum, and
//! each top-level record a maximum packed size checked by [`unpack`]
//! before a byte is read. Fields are added at the end only.

use psio::pssz::Pssz;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub use chat_core::wire::{Entry, Fetched, Have, Part, Space, StateEntries, Summary, Want};

/// A message, device or draft id.
pub type Id = [u8; 16];
/// SHA-256 of bytes: an envelope's content id, a sealed chunk's hash.
pub type Cid = [u8; 32];

// ------------------------------------------------------------------ bounds

/// The only suite: what the key roots give (seal to an app key, verify an
/// app signature) with AES-256-GCM for the content.
pub const SUITE: u8 = 1;
/// To, Cc and Bcc together.
pub const MAX_RECIPIENTS: usize = 32;
pub const MAX_SUBJECT: usize = 250;
/// Bytes (UTF-8) of a message's text.
pub const MAX_BODY: usize = 100 * 1024;
pub const MAX_REFERENCES: usize = 16;
pub const MAX_ATTACHMENTS: usize = 16;
/// Chunks of one attachment: 64 MiB.
pub const MAX_CHUNKS: usize = 64;
pub const MAX_NAME: usize = 255;
pub const MAX_MIME: usize = 127;
/// The most bytes of a packed `Mail`.
pub const MAX_MAIL: usize = 128 * 1024;
/// The most bytes of an envelope (the schema's, with its `SealedMail`) over a direct channel.
pub const MAX_SEALED: usize = 192 * 1024;
/// The most bytes the mailbox takes: an envelope with its `SealedMail`.
pub const MAX_MAILBOX: usize = 64 * 1024;
/// The most bytes of one frame of a direct channel.
pub const MAX_FRAME: usize = 16 * 1024;
pub const MAX_SDP: usize = 12_000;
/// The most bytes the peer introducer passes at once (`dock.peer`).
pub const MAX_PEER: usize = 4096;
pub const PEER_PART_BYTES: usize = 3900;
/// Bytes of a label's name; no `/` in it.
pub const MAX_LABEL: usize = 48;

/// The spaces two devices of one account reconcile (`Space.kind`; `conv` is zero).
pub const SPACE_ENVELOPES: u8 = 0;
pub const SPACE_MARKS: u8 = 1;
pub const SPACE_DRAFTS: u8 = 2;

// ---------------------------------------------------------------- the mail

/// One attachment: its bytes are sealed chunks in the SENDER's Files
/// folder for the app, each `AES-256-GCM(key, nonce = chunk number,
/// plain)` and named by the SHA-256 of the sealed chunk.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Attachment {
    #[psio(max = 255)]
    pub name: String,
    #[psio(max = 127)]
    pub mime: String,
    /// The bytes of the file.
    pub size: u64,
    pub key: [u8; 32],
    #[psio(max = 64)]
    pub chunks: Vec<Cid>,
    /// Each chunk was compressed before it was sealed (`crate::pack`): so
    /// for every file but one of a type that is compressed already.
    pub packed: bool,
}

/// What an envelope opens to.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Mail {
    pub id: Id,
    /// The sender's clock, milliseconds.
    pub sent_ms: u64,
    /// The sender's self-destruct date, seconds: from then on no copy is to be kept or shown.
    pub expires_s: u32,
    #[psio(max = 96)]
    pub from: String,
    #[psio(max = 32)]
    pub to: Vec<String>,
    #[psio(max = 32)]
    pub cc: Vec<String>,
    /// Only in the sender's own copy.
    #[psio(max = 32)]
    pub bcc: Vec<String>,
    #[psio(max = 250)]
    pub subject: String,
    #[psio(max = 102400)]
    pub body: String,
    /// The message this one answers.
    pub in_reply_to: Option<Id>,
    /// The thread: its first message, then the latest ancestors, the parent last.
    #[psio(max = 16)]
    pub references: Vec<Id>,
    #[psio(max = 16)]
    pub attachments: Vec<Attachment>,
}

/// The content key, sealed to one account's key in this app with a one-time key.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Slot {
    #[psio(max = 18)]
    pub to: String,
    /// The version of the roots of `to` it was sealed for.
    pub version: u32,
    #[psio(max = 160)]
    pub boxed: Vec<u8>,
}

/// What the content is bound to (its SHA-256 is the content's AAD).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Header {
    pub suite: u8,
    #[psio(max = 18)]
    pub from: String,
    pub from_version: u32,
    #[psio(max = 34)]
    pub slots: Vec<Slot>,
}

/// A sealed message: of `mail` (it opens to a [`Mail`]) or of `intro` (an [`Intro`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SealedMail {
    pub header: Header,
    pub nonce: [u8; 12],
    #[psio(max = 180000)]
    pub text: Vec<u8>,
    /// The sender's signature in this app.
    #[psio(max = 80)]
    pub sig: Vec<u8>,
}

// -------------------------------------------- clear, signed, with no content

/// "I want to write to you": the ONLY thing sent to an account that has
/// published no key roots. It says who and when, and nothing else.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Knock {
    #[psio(max = 18)]
    pub from: String,
    pub from_version: u32,
    #[psio(max = 18)]
    pub to: String,
    pub at_ms: u64,
    pub nonce: Id,
    #[psio(max = 80)]
    pub sig: Vec<u8>,
}

/// The answer to a knock: "I can be written to now".
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Welcome {
    #[psio(max = 18)]
    pub from: String,
    pub from_version: u32,
    #[psio(max = 18)]
    pub to: String,
    pub nonce: Id,
    pub at_ms: u64,
    #[psio(max = 80)]
    pub sig: Vec<u8>,
}

// ------------------------------------------------------- the direct channel

pub const INTRO_HELLO: u8 = 0;
pub const INTRO_OFFER: u8 = 1;
pub const INTRO_ANSWER: u8 = 2;

/// What an `intro` opens to: how two devices get a data channel.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Intro {
    pub from_device: Id,
    pub to_device: Option<Id>,
    pub cid: [u8; 8],
    /// One of `INTRO_*`.
    pub kind: u8,
    #[psio(max = 12000)]
    pub sdp: String,
    pub at_ms: u64,
}

/// The first frame of a channel, each way: who this is, and the DTLS
/// session it says it in (the fingerprints of the descriptions in use).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Hello {
    #[psio(max = 18)]
    pub account: String,
    pub version: u32,
    pub device: Id,
    pub nonce: [u8; 32],
    pub fp_local: [u8; 32],
    pub fp_remote: [u8; 32],
    #[psio(max = 80)]
    pub sig: Vec<u8>,
}

/// The second: a signature over both nonces and both devices.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Proof {
    #[psio(max = 80)]
    pub sig: Vec<u8>,
}

/// "These envelopes are stored here" (their content ids).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Ack {
    #[psio(max = 256)]
    pub ids: Vec<Cid>,
}

/// A draft, between the devices of one account: the latest stamp holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct DraftRec {
    pub id: Id,
    pub lamport: u64,
    pub device: Id,
    /// Discarded or sent: the mail is empty.
    pub deleted: bool,
    pub mail: Mail,
}

// ------------------------------------------------------------- pack, unpack

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    TooLarge,
    Malformed,
}

pub fn pack<T: psio::pssz::PsszPack<Pssz>>(value: &T, max: usize) -> Result<Vec<u8>, WireError> {
    let bytes = psio::try_to_pssz(value).map_err(|_| WireError::Malformed)?;
    if bytes.len() > max {
        return Err(WireError::TooLarge);
    }
    Ok(bytes)
}

/// The size is checked first, then every bound as the bytes are read.
pub fn unpack<T: psio::pssz::PsszUnpack<Pssz> + psio::pssz::PsszPack<Pssz>>(bytes: &[u8], max: usize) -> Result<T, WireError> {
    if bytes.len() > max {
        return Err(WireError::TooLarge);
    }
    psio::from_pssz::<T>(bytes).map_err(|_| WireError::Malformed)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailError {
    /// To, Cc and Bcc name nobody.
    NoRecipient,
    TooManyRecipients,
    /// This text is no address.
    Address(String),
    /// Somebody is named twice.
    Twice(String),
    Subject,
    Body,
    Attachment,
}

impl Mail {
    /// Everybody it goes to, in order: to, cc, bcc.
    pub fn recipients(&self) -> impl Iterator<Item = &String> {
        self.to.iter().chain(&self.cc).chain(&self.bcc)
    }

    /// What the derives do not bound: each address is one, nobody is named
    /// twice, somebody is named, and an attachment's chunks are those its size needs.
    pub fn check(&self) -> Result<(), MailError> {
        use crate::addr::Address;
        let all: Vec<&String> = self.recipients().collect();
        if all.is_empty() {
            return Err(MailError::NoRecipient);
        }
        if all.len() > MAX_RECIPIENTS {
            return Err(MailError::TooManyRecipients);
        }
        for (at, text) in all.iter().enumerate() {
            match Address::parse(text) {
                Ok(address) if address.to_string() == **text => {}
                _ => return Err(MailError::Address((*text).clone())),
            }
            if all[..at].contains(text) {
                return Err(MailError::Twice((*text).clone()));
            }
        }
        if Address::parse(&self.from).map(|a| a.to_string()) != Ok(self.from.clone()) {
            return Err(MailError::Address(self.from.clone()));
        }
        if self.subject.len() > MAX_SUBJECT || self.subject.contains(['\n', '\r']) {
            return Err(MailError::Subject);
        }
        if self.body.len() > MAX_BODY {
            return Err(MailError::Body);
        }
        for attachment in &self.attachments {
            let chunks = crate::blocks::chunk_count(attachment.size);
            if attachment.name.is_empty() || attachment.name.contains(['/', '\\', '\n', '\r', '\0']) || attachment.chunks.len() as u64 != chunks {
                return Err(MailError::Attachment);
            }
        }
        Ok(())
    }
}
