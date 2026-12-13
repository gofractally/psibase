//! The clear, signed messages: what is sent WITHOUT sealing, because the
//! reader has no key to seal to (a `Knock` and its `Welcome`) or because
//! everybody may read it (a `RoomLine` of a public room). Each is signed by
//! its sender's key in Chat, as a message of its own type (the context),
//! and verified against the sender's keys at the version of its roots that
//! the message names. NOT SIGNED HERE: a maker answers the message with a
//! zero `sig` and what the sender's vault is to sign for it.

use crate::keys::{self, digest, PinnedKey, ToSign};
use crate::wire::{
    self, Account, Knock, KnockSigned, RoomLine, RoomLineSigned, Welcome, WelcomeSigned,
    MAX_ROOM_NAME, MAX_ROOM_TEXT, MIN_ROOM_NAME,
};
use crate::Id;

pub const DOMAIN_KNOCK: &[u8] = b"psibase chat/2/knock";
pub const DOMAIN_WELCOME: &[u8] = b"psibase chat/2/welcome";
pub const DOMAIN_ROOM_LINE: &[u8] = b"psibase chat/2/room-line";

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

fn knock_to_sign(knock: &KnockSigned) -> ToSign {
    ToSign::of(
        "knock",
        digest(
            DOMAIN_KNOCK,
            &wire::pack(knock).expect("a KnockSigned is fixed-size"),
        ),
    )
}

fn welcome_to_sign(welcome: &WelcomeSigned) -> ToSign {
    ToSign::of(
        "welcome",
        digest(
            DOMAIN_WELCOME,
            &wire::pack(welcome).expect("a WelcomeSigned is fixed-size"),
        ),
    )
}

fn fresh(at_ms: u64, now_ms: u64) -> bool {
    at_ms.abs_diff(now_ms) <= KNOCK_WINDOW_MS
}

/// "`from` wants to write to `to`". `nonce`: 16 fresh random bytes.
pub fn make_knock(
    from: Account,
    from_version: u32,
    to: Account,
    at_ms: u64,
    nonce: [u8; 16],
) -> (Knock, ToSign) {
    let knock = KnockSigned {
        from,
        from_version,
        to,
        at_ms,
        nonce,
    };
    let what = knock_to_sign(&knock);
    (
        Knock {
            knock,
            sig: [0u8; 64],
        },
        what,
    )
}

/// Whether a knock the carrier says is from `from` is one: for `me`, in
/// time, and signed by `sender`, the keys of `from` at the version of its roots
/// that the knock names.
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
    if !keys::verify(sender, &knock_to_sign(said), &knock.sig) {
        return Err(ClearError::BadSignature);
    }
    if !fresh(said.at_ms, now_ms) {
        return Err(ClearError::Stale);
    }
    Ok(())
}

/// The answer to `knock`, by the account it was for, which has version
/// `version` of a key row now.
pub fn make_welcome(me: Account, version: u32, knock: &Knock, at_ms: u64) -> (Welcome, ToSign) {
    let welcome = WelcomeSigned {
        from: me,
        from_version: version,
        to: knock.knock.from,
        nonce: knock.knock.nonce,
        at_ms,
    };
    let what = welcome_to_sign(&welcome);
    (
        Welcome {
            welcome,
            sig: [0u8; 64],
        },
        what,
    )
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
    if !keys::verify(sender, &welcome_to_sign(said), &welcome.sig) {
        return Err(ClearError::BadSignature);
    }
    if !fresh(said.at_ms, now_ms) {
        return Err(ClearError::Stale);
    }
    Ok(())
}

/// Whether a room's name and a line's text are allowed: a name of 3 to 32
/// bytes, a text of 1 to `MAX_ROOM_TEXT`.
fn line_allowed(line: &RoomLineSigned) -> bool {
    (MIN_ROOM_NAME..=MAX_ROOM_NAME).contains(&line.room.len())
        && !line.text.is_empty()
        && line.text.len() <= MAX_ROOM_TEXT
}

fn line_to_sign(line: &RoomLineSigned) -> Result<ToSign, ClearError> {
    Ok(ToSign::of(
        "room-line",
        digest(
            DOMAIN_ROOM_LINE,
            &wire::pack(line).map_err(|_| ClearError::Malformed)?,
        ),
    ))
}

/// A line of the public room `room`, by `author`.
#[allow(clippy::too_many_arguments)]
pub fn make_room_line(
    room: &str,
    id: Id,
    author: Account,
    author_version: u32,
    at_ms: u64,
    text: &str,
    reply_to: Option<Id>,
) -> Result<(RoomLine, ToSign), ClearError> {
    let line = RoomLineSigned {
        room: room.to_string(),
        id,
        author,
        author_version,
        at_ms,
        text: text.to_string(),
        reply_to,
    };
    if !line_allowed(&line) {
        return Err(ClearError::Malformed);
    }
    let what = line_to_sign(&line)?;
    Ok((
        RoomLine {
            line,
            sig: [0u8; 64],
        },
        what,
    ))
}

/// Whether a line is its author's: signed by `author`, the key row of the
/// account and version the line names.
pub fn verify_room_line(line: &RoomLine, author: &PinnedKey) -> Result<(), ClearError> {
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
    if !keys::verify(author, &line_to_sign(said)?, &line.sig) {
        return Err(ClearError::BadSignature);
    }
    Ok(())
}
