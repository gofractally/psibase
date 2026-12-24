//! The clear, signed messages: what is sent WITHOUT sealing, because the
//! reader has no key to seal to (a `Knock` and its `Welcome`) or because
//! everybody may read it (a `RoomLine` of a public room, and a `RoomNote`
//! on one of its messages). Each is signed by
//! its sender's chat signing key under a label of its own, and verified
//! against the key row of the version it names.
//!
//! A ROOM'S LINE AND NOTE ARE VERIFIED INSIDE THE CRATE ONLY. That a line
//! is its author's says nothing of the room it came in, nor of what its
//! author may do there: `crate::room` asks all of it, and is the one door
//! that says a line or a note is good.

use crate::keys::{verify_digest, Identity, PinnedKey};
use crate::label::{digest, Label};
use crate::wire::{
    self, Account, Knock, KnockSigned, RoomLine, RoomLineSigned, RoomNote, RoomNoteSigned,
    RoomNoteWhat, Welcome, WelcomeSigned, MAX_ROOM_NAME, MAX_ROOM_TEXT, MIN_ROOM_NAME,
};
use crate::Id;

/// A knock, or its welcome, older or newer than this against the reader's
/// clock is not taken.
pub const KNOCK_WINDOW_MS: u64 = 24 * 3600 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearError {
    /// Not from the account the carrier says it is from.
    WrongSender,
    /// Not for this account.
    NotForMe,
    /// Signed by another version of the key row than the one given.
    WrongKeyVersion,
    BadSignature,
    /// Too old, or from the future.
    Stale,
    /// Not the answer to that knock.
    WrongKnock,
    /// A room's name or a line's text that is not allowed.
    Malformed,
}

fn knock_digest(knock: &KnockSigned) -> [u8; 32] {
    digest(
        Label::Knock,
        &wire::pack(knock).expect("a KnockSigned is fixed-size"),
    )
}

fn welcome_digest(welcome: &WelcomeSigned) -> [u8; 32] {
    digest(
        Label::Welcome,
        &wire::pack(welcome).expect("a WelcomeSigned is fixed-size"),
    )
}

fn fresh(at_ms: u64, now_ms: u64) -> bool {
    at_ms.abs_diff(now_ms) <= KNOCK_WINDOW_MS
}

/// "`from` wants to write to `to`". `nonce`: 16 fresh random bytes.
pub fn make_knock(
    identity: &Identity,
    from: Account,
    from_version: u32,
    to: Account,
    at_ms: u64,
    nonce: [u8; 16],
) -> Knock {
    let knock = KnockSigned {
        from,
        from_version,
        to,
        at_ms,
        nonce,
    };
    let sig = identity.sign_digest(&knock_digest(&knock));
    Knock { knock, sig }
}

/// Whether a knock the carrier says is from `from` is one: for `me`, in
/// time, and signed by `sender`, the key row of `from` at the version the
/// knock names.
pub fn verify_knock(
    knock: &Knock,
    from: Account,
    me: Account,
    sender: &PinnedKey,
    now_ms: u64,
) -> Result<(), ClearError> {
    let said = &knock.knock;
    if said.from != from || sender.account != from {
        return Err(ClearError::WrongSender);
    }
    if said.to != me {
        return Err(ClearError::NotForMe);
    }
    if said.from_version != sender.version {
        return Err(ClearError::WrongKeyVersion);
    }
    if !verify_digest(&sender.sign, &knock_digest(said), &knock.sig) {
        return Err(ClearError::BadSignature);
    }
    if !fresh(said.at_ms, now_ms) {
        return Err(ClearError::Stale);
    }
    Ok(())
}

/// The answer to `knock`, by the account it was for, which has version
/// `version` of a key row now.
pub fn make_welcome(
    identity: &Identity,
    me: Account,
    version: u32,
    knock: &Knock,
    at_ms: u64,
) -> Welcome {
    let welcome = WelcomeSigned {
        from: me,
        from_version: version,
        to: knock.knock.from,
        nonce: knock.knock.nonce,
        at_ms,
    };
    let sig = identity.sign_digest(&welcome_digest(&welcome));
    Welcome { welcome, sig }
}

/// Whether `welcome` answers `knock` (this account's own): from the account
/// knocked at, signed by `sender`, its key row at the version it names.
pub fn verify_welcome(
    welcome: &Welcome,
    knock: &KnockSigned,
    sender: &PinnedKey,
    now_ms: u64,
) -> Result<(), ClearError> {
    let said = &welcome.welcome;
    if said.from != knock.to || sender.account != said.from {
        return Err(ClearError::WrongSender);
    }
    if said.to != knock.from || said.nonce != knock.nonce {
        return Err(ClearError::WrongKnock);
    }
    if said.from_version != sender.version {
        return Err(ClearError::WrongKeyVersion);
    }
    if !verify_digest(&sender.sign, &welcome_digest(said), &welcome.sig) {
        return Err(ClearError::BadSignature);
    }
    if !fresh(said.at_ms, now_ms) {
        return Err(ClearError::Stale);
    }
    Ok(())
}

/// Whether these bytes may be a room's name: 3 to 32 of them.
fn room_named(room: &str) -> bool {
    (MIN_ROOM_NAME..=MAX_ROOM_NAME).contains(&room.len())
}

/// Whether a room's name and a line's text are allowed: a name of 3 to 32
/// bytes, a text of 1 to `MAX_ROOM_TEXT`. (More earlier messages than
/// `MAX_ROOM_AFTER` do not pack, so such a line has no digest.)
fn line_allowed(line: &RoomLineSigned) -> bool {
    room_named(&line.room) && !line.text.is_empty() && line.text.len() <= MAX_ROOM_TEXT
}

fn line_digest(line: &RoomLineSigned) -> Result<[u8; 32], ClearError> {
    Ok(digest(
        Label::RoomLine,
        &wire::pack(line).map_err(|_| ClearError::Malformed)?,
    ))
}

/// A line of the public room `room`, by `author`. `after`: the newest
/// messages of the room this device holds, at most `MAX_ROOM_AFTER`. They
/// are inside what is signed, as all of the line is.
#[allow(clippy::too_many_arguments)]
pub fn make_room_line(
    identity: &Identity,
    room: &str,
    id: Id,
    author: Account,
    author_version: u32,
    at_ms: u64,
    text: &str,
    reply_to: Option<Id>,
    after: &[Id],
) -> Result<RoomLine, ClearError> {
    let line = RoomLineSigned {
        room: room.to_string(),
        id,
        author,
        author_version,
        at_ms,
        text: text.to_string(),
        reply_to,
        after: after.to_vec(),
    };
    if !line_allowed(&line) {
        return Err(ClearError::Malformed);
    }
    let sig = identity.sign_digest(&line_digest(&line)?);
    Ok(RoomLine { line, sig })
}

/// Whether a line is its author's: signed by `author`, the key row of the
/// account and version the line names. (For `crate::room::judge_line`,
/// which asks the rest.)
pub(crate) fn verify_room_line(line: &RoomLine, author: &PinnedKey) -> Result<(), ClearError> {
    let said = &line.line;
    if !line_allowed(said) {
        return Err(ClearError::Malformed);
    }
    if said.author != author.account {
        return Err(ClearError::WrongSender);
    }
    if said.author_version != author.version {
        return Err(ClearError::WrongKeyVersion);
    }
    if !verify_digest(&author.sign, &line_digest(said)?, &line.sig) {
        return Err(ClearError::BadSignature);
    }
    Ok(())
}

fn note_digest(note: &RoomNoteSigned) -> [u8; 32] {
    digest(
        Label::RoomNote,
        &wire::pack(note).expect("a RoomNoteSigned with a room's name is within its size"),
    )
}

/// A note on a message of the public room `room`, by `author`. `id`: the
/// note's own, 16 fresh random bytes.
pub fn make_room_note(
    identity: &Identity,
    room: &str,
    id: Id,
    author: Account,
    author_version: u32,
    at_ms: u64,
    what: RoomNoteWhat,
) -> Result<RoomNote, ClearError> {
    if !room_named(room) {
        return Err(ClearError::Malformed);
    }
    let note = RoomNoteSigned {
        room: room.to_string(),
        id,
        author,
        author_version,
        at_ms,
        what,
    };
    let sig = identity.sign_digest(&note_digest(&note));
    Ok(RoomNote { note, sig })
}

/// Whether a note is its author's: signed by `author`, the key row of the
/// account and version the note names. (Whether its author MAY say what it
/// says is not asked here: `crate::room::judge_note` asks it, and the rest.)
pub(crate) fn verify_room_note(note: &RoomNote, author: &PinnedKey) -> Result<(), ClearError> {
    let said = &note.note;
    if !room_named(&said.room) {
        return Err(ClearError::Malformed);
    }
    if said.author != author.account {
        return Err(ClearError::WrongSender);
    }
    if said.author_version != author.version {
        return Err(ClearError::WrongKeyVersion);
    }
    if !verify_digest(&author.sign, &note_digest(said), &note.sig) {
        return Err(ClearError::BadSignature);
    }
    Ok(())
}
