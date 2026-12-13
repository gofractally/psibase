//! Chat's bounds and its live events, with no dependency on the chain.
//!
//! The service (`chat`) emits these events and holds its inputs to these
//! bounds; a client reads the events and packs its actions inside the
//! bounds. Nothing here links the node's interface, so a client plugin can
//! depend on this crate alone.
//!
//! Every record is pssz (psio derives). An account is its number (`u64`),
//! which packs exactly as the chain's `AccountNumber` does.

/// An account, as its number.
pub type Account = u64;

/// The name of the network's own room: the one room every account is in.
///
/// The name is reserved (`createRoom` refuses it to everybody) and its row
/// is made by the service itself when the package is installed (`init`),
/// owned by the service's own account (`chat`). It is public, and nobody
/// joins or leaves it on chain: who is in it is who is connected, which no
/// table holds, so its `members` is always 0 and it has no place in the
/// featured order. It cannot be closed, made private or handed over. Its
/// `title` and `picture` are EMPTY and stay so: a view shows the network's
/// own name and logo there, read from Branding when shown.
pub const DEFAULT_ROOM: &str = "everyone";

/// The bounds of the service's inputs and what it keeps.
pub mod limits {
    /// The most bytes of one sealed mail.
    pub const MAX_BODY: usize = 16 * 1024;
    /// The most accounts one mail is addressed to.
    pub const MAX_RECIPIENTS: usize = 32;
    /// The most bytes of one signal. With its sender it fits an event.
    pub const MAX_SIGNAL: usize = 1900;
    /// The most accounts one signal is sent to: an event's audience.
    pub const MAX_SIGNAL_READERS: usize = 64;
    /// How long a mail is kept when its sender gives no time (`ttl` 0), in seconds.
    pub const DEFAULT_TTL: u32 = 30 * 24 * 3600;
    pub const MIN_TTL: u32 = 60;
    pub const MAX_TTL: u32 = 30 * 24 * 3600;
    /// The most expired mails one `send` removes before it stores its own.
    pub const CLEAR_PER_SEND: u32 = 2;
    /// The most expired mails one `sweep` removes.
    pub const MAX_SWEEP: u8 = 32;
    /// The most mails one `ack` acknowledges.
    pub const MAX_ACK: usize = 64;
    /// A mail of at most this many bytes travels whole in its `Mail` event;
    /// a larger one is announced with an empty `body` and fetched by query.
    pub const EVENT_INLINE_BODY: usize = 1536;

    // The registry of rooms.

    /// A room's name is text of this many bytes (`a_room_name`).
    pub const ROOM_NAME_MIN: usize = 3;
    pub const ROOM_NAME_MAX: usize = 32;
    /// The most bytes of a room's title (at least 1, one line).
    pub const MAX_TITLE: usize = 64;
    /// The most bytes of a room's description (one line; may be empty).
    pub const MAX_DESCRIPTION: usize = 160;
    /// A picture: the binary content id (CID version 1, sha2-256) of a file
    /// kept in Files, or nothing at all for none.
    pub const PICTURE_LEN: usize = 36;
    /// An accent is a hue in degrees, below this.
    pub const HUES: u16 = 360;
    /// The most admins of a room (the owner is not one of them: it has no row).
    pub const MAX_ADMINS: u16 = 64;
    /// The most bytes of an admin's title (one line; may be empty).
    pub const MAX_ADMIN_TITLE: usize = 32;
    /// The most bytes of a ban's reason (one line; may be empty).
    pub const MAX_REASON: usize = 160;
    /// The most bytes of a link's label (one line; may be empty).
    pub const MAX_LABEL: usize = 32;
    /// A link's id: a compressed secp256k1 public key (`02` or `03`, then x).
    pub const LINK_ID_LEN: usize = 33;
    /// A link join's signature: r then s, each 32 bytes, s in the low half.
    pub const LINK_SIG_LEN: usize = 64;
    /// The most links of a room that are neither revoked nor expired.
    pub const MAX_LINKS: usize = 32;
    /// The most link rows of a room, live or not: past it `makeLink` asks
    /// for a sweep first. (It bounds the rows `makeLink` reads.)
    pub const MAX_LINK_ROWS: usize = 64;
    /// A link that is over (revoked, expired or used up) can be swept once
    /// it was made this many seconds ago.
    pub const LINK_KEPT: u32 = 24 * 3600;
    /// Slow mode: at most this many seconds between a member's lines (0: off).
    pub const MAX_SLOW: u32 = 3600;
    /// The room's timer for self-deleting lines: 0 (off), or seconds in this range.
    pub const MIN_TIMER: u32 = 5;
    pub const MAX_TIMER: u32 = 4 * 7 * 24 * 3600;
    /// The most days, and the most lines, a history limit names.
    pub const MAX_KEEP_DAYS: u32 = 3650;
    pub const MAX_KEEP_COUNT: u32 = 1_000_000;
    /// The entries of the admin log a room keeps: whoever writes one more
    /// removes the oldest.
    pub const MAX_LOG: u64 = 1024;
    /// The most bytes of a log entry's detail.
    pub const MAX_DETAIL: usize = 200;
    /// The most rows one `sweepRoom` removes.
    pub const MAX_ROOM_SWEEP: u8 = 64;

    /// Whether `byte` is one a room's name is written with: `a` to `z`, a
    /// digit or `-`.
    pub fn name_byte(byte: u8) -> bool {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
    }

    /// Whether `name` can be a room's: 3 to 32 of `a` to `z`, the digits
    /// and `-`, a letter first, no `-` last and no two `-` together. It is
    /// kept as this text, and the order of rooms by name is the order of
    /// these bytes.
    pub fn a_room_name(name: &str) -> bool {
        let bytes = name.as_bytes();
        (ROOM_NAME_MIN..=ROOM_NAME_MAX).contains(&bytes.len())
            && bytes[0].is_ascii_lowercase()
            && bytes[bytes.len() - 1] != b'-'
            && bytes.iter().all(|byte| name_byte(*byte))
            && !bytes.windows(2).any(|pair| pair == b"--")
    }

    /// Whether these four bytes then a digest can be a content id of Files:
    /// version 1, codec raw (0x55) or dag-pb (0x70), sha2-256, 32 bytes.
    pub fn a_picture(picture: &[u8]) -> bool {
        picture.is_empty() || (picture.len() == PICTURE_LEN && picture[0] == 1 && (picture[1] == 0x55 || picture[1] == 0x70) && picture[2] == 0x12 && picture[3] == 0x20)
    }

    /// Text of one line: no control character.
    pub fn one_line(text: &str) -> bool {
        !text.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
    }
}

/// The rights of an admin: the bits of `Admin.rights`. The owner holds all
/// of them, always, and has no admin row.
pub mod rights {
    /// Change title, description, picture, accent, and the modes (slow,
    /// announcement, member defaults, timer, history limits).
    pub const INFO: u32 = 1;
    /// Delete anyone's line, and all lines of an account (signed lines, off chain).
    pub const DELETE: u32 = 2;
    /// Ban, unban, mute, unmute.
    pub const BAN: u32 = 4;
    /// Make and revoke links, approve and deny requests, turn requests on or off.
    pub const INVITE: u32 = 8;
    /// Pin and unpin (signed lines, off chain).
    pub const PIN: u32 = 16;
    /// Open, rename, close topics (signed lines, off chain).
    pub const TOPICS: u32 = 32;
    /// Name and remove admins, within the rule (`may_set`).
    pub const ADMINS: u32 = 64;
    pub const ALL: u32 = 127;
    /// The preset the screens call a moderator. The chain keeps only bits.
    pub const MODERATOR: u32 = DELETE | BAN | INVITE;

    /// The word for one right, as the refusals say it.
    pub fn word(right: u32) -> &'static str {
        match right {
            INFO => "info",
            DELETE => "delete",
            BAN => "ban",
            INVITE => "invite",
            PIN => "pin",
            TOPICS => "topics",
            ADMINS => "admins",
            _ => "unknown",
        }
    }

    /// Whether every right of `these` is among `held`.
    pub fn within(these: u32, held: u32) -> bool {
        these & !held == 0
    }
}

/// What a member who is not an admin may do: the bits of `Room.defaults`.
pub mod permissions {
    pub const TEXT: u32 = 1;
    pub const MEDIA: u32 = 2;
    // (4 was "add members". Who may invite is not a member permission an
    // admin sets: it is the room's `invite`, which the owner sets. The
    // bit is not used again.)
    pub const PIN: u32 = 8;
    pub const ALL: u32 = TEXT | MEDIA | PIN;
    /// A new room's: text and media.
    pub const NEW_ROOM: u32 = TEXT | MEDIA;
}

/// WHO MAY INVITE into an invite-only room (`Room.invite`): the owner's
/// choice, one of three. A public room has no invitations: anybody joins.
pub mod invite {
    /// Any member. The chain keeps no member list of an invite-only room,
    /// so it cannot hold anybody to this: on chain the room's links and
    /// requests stay with `ADMINS`, and a member's invitation is the
    /// room's key passed on by that member's device, which the members'
    /// devices judge against the room's signed roster.
    pub const MEMBERS: u8 = 0;
    /// The owner, and the admins the owner (or an admin who may) gave the
    /// invite right. A new room's.
    pub const ADMINS: u8 = 1;
    /// The owner alone.
    pub const OWNER: u8 = 2;
    pub const NEW_ROOM: u8 = ADMINS;

    pub fn a_choice(who: u8) -> bool {
        who <= OWNER
    }
}

/// A room's history limits, each a kind and a number. (Two plain fields
/// each, in the row, the action and the event: `Days(n)` is kind `DAYS`
/// with `n`.)
pub mod history {
    /// `keep`: how much history the room keeps at all.
    pub const KEEP_ALL: u8 = 0;
    pub const KEEP_DAYS: u8 = 1;
    pub const KEEP_COUNT: u8 = 2;
    /// `newcomer`: how much of the kept history one who joins is given.
    pub const NEWCOMER_NOTHING: u8 = 0;
    pub const NEWCOMER_LAST: u8 = 1;
    pub const NEWCOMER_ALL_KEPT: u8 = 2;

    /// Whether (`kind`, `n`) is a `keep`: `n` is 0 for all, 1 to
    /// `MAX_KEEP_DAYS` days, 1 to `MAX_KEEP_COUNT` lines.
    pub fn a_keep(kind: u8, n: u32) -> bool {
        match kind {
            KEEP_ALL => n == 0,
            KEEP_DAYS => (1..=crate::limits::MAX_KEEP_DAYS).contains(&n),
            KEEP_COUNT => (1..=crate::limits::MAX_KEEP_COUNT).contains(&n),
            _ => false,
        }
    }

    /// Whether (`kind`, `n`) is a `newcomer`: `n` is 1 to `MAX_KEEP_COUNT`
    /// for the last lines, 0 otherwise.
    pub fn a_newcomer(kind: u8, n: u32) -> bool {
        match kind {
            NEWCOMER_NOTHING | NEWCOMER_ALL_KEPT => n == 0,
            NEWCOMER_LAST => (1..=crate::limits::MAX_KEEP_COUNT).contains(&n),
            _ => false,
        }
    }
}

/// The admin log: what each entry is, and what its detail says. A detail
/// is `word=number` fields with one space between them, in the order
/// given here, and then (for some kinds) free text to the end.
pub mod log {
    /// The kind of a log entry: `LogEntry.kind` is this number.
    #[repr(u8)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub enum Kind {
        /// The room was made. `private=0|1`
        Created = 0,
        /// `editRoom`. Detail: the new title.
        Edited = 1,
        /// `setModes`. `announce= slow= defaults= timer= keep=<kind>:<n> newcomer=<kind>:<n>`
        Modes = 2,
        /// `setRequests`. `on=0|1`
        Requests = 3,
        /// `setPrivate`. `private=0|1 epoch=`
        Private = 4,
        /// `setAdmin` that made or changed an admin (the subject). `rights=` then the title.
        AdminSet = 5,
        /// `setAdmin` with no rights: the subject is an admin no longer.
        AdminRemoved = 6,
        /// `resign` (or an admin leaving a public room). The subject is the actor.
        Resigned = 7,
        /// `handOver`: the subject is the new owner.
        HandedOver = 8,
        /// `ban`. `until=` (0: no end) `epoch=` then the reason.
        Banned = 9,
        Unbanned = 10,
        /// `mute`. `until=`
        Muted = 11,
        Unmuted = 12,
        /// `makeLink`. `id=<hex> expires= limit=` (0: none) then the label.
        LinkMade = 13,
        /// `revokeLink`. `id=<hex>`
        LinkRevoked = 14,
        Approved = 15,
        Denied = 16,
        Admitted = 17,
        Closed = 18,
        /// `setInvite`. `who=0|1|2` (`crate::invite`)
        Invite = 19,
    }

    impl Kind {
        pub const ALL: [Kind; 20] = [
            Kind::Created, Kind::Edited, Kind::Modes, Kind::Requests, Kind::Private, Kind::AdminSet, Kind::AdminRemoved, Kind::Resigned, Kind::HandedOver, Kind::Banned,
            Kind::Unbanned, Kind::Muted, Kind::Unmuted, Kind::LinkMade, Kind::LinkRevoked, Kind::Approved, Kind::Denied, Kind::Admitted, Kind::Closed, Kind::Invite,
        ];

        pub fn of(kind: u8) -> Option<Kind> {
            Kind::ALL.get(kind as usize).copied()
        }
    }

    /// A detail held to `MAX_DETAIL` bytes: cut at a character.
    pub fn held(mut detail: String) -> String {
        let mut end = detail.len().min(crate::limits::MAX_DETAIL);
        while !detail.is_char_boundary(end) {
            end -= 1;
        }
        detail.truncate(end);
        detail
    }
}

/// What a link's key signs to let one account in: the words that say what
/// the signature is for, the room's name and the account that joins. The
/// signature names the joiner, so a watcher of the transaction pool cannot
/// take the link for itself. (The chain's id is not part of it: the action
/// is sent by the joiner itself, so a signature carried to another chain
/// lets in nobody but the account that asked for it.)
pub const LINK_DOMAIN: &str = "chat room link";

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub struct LinkJoin {
    /// `LINK_DOMAIN`.
    pub domain: String,
    pub room: String,
    pub account: Account,
}

/// The digest `joinByLink`'s signature is over: SHA-256 of the pssz of
/// `LinkJoin { LINK_DOMAIN, room, account }`. The signature is ECDSA over
/// secp256k1 of this digest by the link's key, as r then s (64 bytes) with
/// s in the low half. The one definition: the service checks against it
/// and a client signs it.
pub fn link_join_digest(room: &str, account: Account) -> [u8; 32] {
    use sha2::Digest;
    let message = psio::to_pssz(&LinkJoin { domain: LINK_DOMAIN.to_string(), room: room.to_string(), account });
    sha2::Sha256::digest(&message).into()
}

/// A link's key as the chain's signature service (`verify-k1`) takes a
/// key: the DER SubjectPublicKeyInfo of a compressed secp256k1 point. A
/// fixed head (the curve's AlgorithmIdentifier and the bit string's head)
/// and then the 33 bytes. This is that service's input form, not a format
/// of Chat's: nothing is stored or sent in it.
pub fn link_key_spki(id: &[u8]) -> Vec<u8> {
    const HEAD: [u8; 23] = [0x30, 0x36, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x22, 0x00];
    let mut key = HEAD.to_vec();
    key.extend_from_slice(id);
    key
}

/// The live events: streamed to the pages that are open, stored nowhere.
/// Each reports something that is already in a table (or, for a signal,
/// something that is kept nowhere at all).
pub mod events {
    use crate::Account;
    use event_wire::Audience;
    use psio::{PsszPack, PsszUnpack, ToPsszSchema};

    /// Which of the service's events a body is: the number a subscription
    /// selects it by.
    pub mod index {
        // (0 was the event of the key directory, which is gone: the number is not used again.)
        pub const MAIL: u8 = 1;
        pub const ACKED: u8 = 2;
        pub const SIGNAL: u8 = 3;
        pub const ROOM_CHANGED: u8 = 4;
        pub const ROOM_ADMIN: u8 = 5;
        pub const ROOM_MEMBER: u8 = 6;
        pub const ROOM_BAN: u8 = 7;
        pub const ROOM_MUTE: u8 = 8;
        pub const ROOM_REQUEST: u8 = 9;
        pub const ROOM_LINK: u8 = 10;
        pub const ROOM_HINT: u8 = 11;
        pub const ROOM_STANDING: u8 = 12;
    }

    /// A mail was stored: the row a recipient's inbox gains. To its
    /// recipients. `body` is the whole body when `size` is at most
    /// `EVENT_INLINE_BODY`; otherwise it is empty and the reader fetches
    /// the mail by its id (`mail(user, id)`).
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct Mail {
        pub id: u64,
        pub from: Account,
        pub sent: u32,
        pub expires: u32,
        pub size: u32,
        pub body: Vec<u8>,
    }

    /// `account` acknowledged these mails: its inbox no longer has them.
    /// To that account only.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct Acked {
        pub account: Account,
        pub ids: Vec<u64>,
    }

    /// A sealed signal from `from`. Kept nowhere: it reaches the readers
    /// that are connected when it is sent, and nobody else, ever.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct Signal {
        pub from: Account,
        pub data: Vec<u8>,
    }

    // THE ROOM EVENTS. Of a PUBLIC room each says what changed, to
    // everybody. Of a PRIVATE room none of them is sent: in its place goes
    // a `RoomHint`, the room's name and which of these it stands for, and
    // a reader that may know more asks. (`RoomChanged` with `present`
    // false, a room closed, is the name and nothing else, and is sent for
    // either.) `name`: the room's name, as text, in every one.

    /// A room was made or changed: its whole new row, as the queries give
    /// it (`room`); or `present` false and nothing else for a room that
    /// was closed (and then it is gone from every list). `keeper` 0: none.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomChanged {
        pub name: String,
        pub present: bool,
        pub title: String,
        pub description: String,
        pub picture: Vec<u8>,
        pub accent: u16,
        pub owner: Account,
        pub private: bool,
        pub announce: bool,
        pub slow: u32,
        pub timer: u32,
        pub keep_kind: u8,
        pub keep_n: u32,
        pub newcomer_kind: u8,
        pub newcomer_n: u32,
        pub requests: bool,
        pub defaults: u32,
        pub invite: u8,
        pub epoch: u32,
        pub created: u32,
        pub keeper: Account,
        pub members: u32,
        pub admins: u16,
        pub bans: u32,
    }

    /// `account` is an admin of the room with these rights and this title,
    /// or (`rights` 0) an admin no longer. `admins`: how many the room has now.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomAdmin {
        pub name: String,
        pub account: Account,
        pub rights: u32,
        pub title: String,
        pub admins: u16,
    }

    /// `account` joined (or left) the room `name`, which now has `members`
    /// members. Small, since it is the event of every join.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomMember {
        pub name: String,
        pub account: Account,
        pub joined: bool,
        pub members: u32,
    }

    /// `account` was banned from the room until `until` (0: with no end),
    /// or the ban was lifted. A banned account is no member, no admin and
    /// has no request any more; `members` and `bans` are the room's counts
    /// after it. A member's client refuses a banned author's lines from here on.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomBan {
        pub name: String,
        pub account: Account,
        pub banned: bool,
        pub until: u32,
        pub members: u32,
        pub bans: u32,
    }

    /// `account` was muted in the room until `until`, or the mute was lifted.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomMute {
        pub name: String,
        pub account: Account,
        pub muted: bool,
        pub until: u32,
    }

    /// `account` asks to join the room (`waiting`), or its request is
    /// gone: approved, denied, admitted, withdrawn or ended by a ban.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomRequest {
        pub name: String,
        pub account: Account,
        pub waiting: bool,
    }

    /// A link of the room was made, used or revoked: its id (the public
    /// key), how often it was used, and whether it is revoked.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomLink {
        pub name: String,
        pub id: Vec<u8>,
        pub used: u32,
        pub revoked: bool,
    }

    /// Something of the PRIVATE room `name` changed: `kind` is the index
    /// of the event that would have said what (`index::ROOM_CHANGED` …
    /// `index::ROOM_LINK`). The room and the kind only.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomHint {
        pub name: String,
        pub kind: u8,
    }

    /// What `account` is to the room `name` changed (member, admin, owner,
    /// banned, muted, asking): its `standing` and its `myRooms` are to be
    /// asked again. To that account only, of a public room or a private one.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomStanding {
        pub name: String,
        pub account: Account,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Event {
        Mail(Mail),
        Acked(Acked),
        Signal(Signal),
        RoomChanged(RoomChanged),
        RoomAdmin(RoomAdmin),
        RoomMember(RoomMember),
        RoomBan(RoomBan),
        RoomMute(RoomMute),
        RoomRequest(RoomRequest),
        RoomLink(RoomLink),
        RoomHint(RoomHint),
        RoomStanding(RoomStanding),
    }

    impl Event {
        pub fn index(&self) -> u8 {
            match self {
                Event::Mail(_) => index::MAIL,
                Event::Acked(_) => index::ACKED,
                Event::Signal(_) => index::SIGNAL,
                Event::RoomChanged(_) => index::ROOM_CHANGED,
                Event::RoomAdmin(_) => index::ROOM_ADMIN,
                Event::RoomMember(_) => index::ROOM_MEMBER,
                Event::RoomBan(_) => index::ROOM_BAN,
                Event::RoomMute(_) => index::ROOM_MUTE,
                Event::RoomRequest(_) => index::ROOM_REQUEST,
                Event::RoomLink(_) => index::ROOM_LINK,
                Event::RoomHint(_) => index::ROOM_HINT,
                Event::RoomStanding(_) => index::ROOM_STANDING,
            }
        }

        /// The event's data: its record, as pssz.
        pub fn data(&self) -> Vec<u8> {
            match self {
                Event::Mail(e) => psio::to_pssz(e),
                Event::Acked(e) => psio::to_pssz(e),
                Event::Signal(e) => psio::to_pssz(e),
                Event::RoomChanged(e) => psio::to_pssz(e),
                Event::RoomAdmin(e) => psio::to_pssz(e),
                Event::RoomMember(e) => psio::to_pssz(e),
                Event::RoomBan(e) => psio::to_pssz(e),
                Event::RoomMute(e) => psio::to_pssz(e),
                Event::RoomRequest(e) => psio::to_pssz(e),
                Event::RoomLink(e) => psio::to_pssz(e),
                Event::RoomHint(e) => psio::to_pssz(e),
                Event::RoomStanding(e) => psio::to_pssz(e),
            }
        }

        /// The event a body carries (`event_wire::unpack_body` gives the
        /// index and the data); none for an index or data that is not ours.
        pub fn unpack(index: u8, data: &[u8]) -> Option<Event> {
            Some(match index {
                index::MAIL => Event::Mail(psio::from_pssz(data).ok()?),
                index::ACKED => Event::Acked(psio::from_pssz(data).ok()?),
                index::SIGNAL => Event::Signal(psio::from_pssz(data).ok()?),
                index::ROOM_CHANGED => Event::RoomChanged(psio::from_pssz(data).ok()?),
                index::ROOM_ADMIN => Event::RoomAdmin(psio::from_pssz(data).ok()?),
                index::ROOM_MEMBER => Event::RoomMember(psio::from_pssz(data).ok()?),
                index::ROOM_BAN => Event::RoomBan(psio::from_pssz(data).ok()?),
                index::ROOM_MUTE => Event::RoomMute(psio::from_pssz(data).ok()?),
                index::ROOM_REQUEST => Event::RoomRequest(psio::from_pssz(data).ok()?),
                index::ROOM_LINK => Event::RoomLink(psio::from_pssz(data).ok()?),
                index::ROOM_HINT => Event::RoomHint(psio::from_pssz(data).ok()?),
                index::ROOM_STANDING => Event::RoomStanding(psio::from_pssz(data).ok()?),
                _ => return None,
            })
        }

        /// The record the node's `emitEvent` takes. Who may read is a part
        /// of each kind and cannot be forgotten: an
        /// acknowledgement goes to its account alone, and a mail or a
        /// signal goes to `to` (its recipients), which is not used for the
        /// others. A room event is public (of a private room only the hint
        /// is ever made); an account's own standing goes to it alone. None
        /// for a mail or a signal to nobody: a live event that nobody is
        /// sent did nothing.
        pub fn pack(&self, to: &[Account]) -> Option<Vec<u8>> {
            let audience = match self {
                Event::RoomChanged(_) | Event::RoomAdmin(_) | Event::RoomMember(_) | Event::RoomBan(_) | Event::RoomMute(_) | Event::RoomRequest(_) | Event::RoomLink(_) | Event::RoomHint(_) => Audience::Public,
                Event::Acked(e) => Audience::of(&[e.account]),
                Event::RoomStanding(e) => Audience::of(&[e.account]),
                Event::Mail(_) | Event::Signal(_) => Audience::of(to),
            };
            if matches!(&audience, Audience::Accounts(list) if list.is_empty()) {
                return None;
            }
            Some(event_wire::pack(&audience, self.index(), &self.data()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::events::*;
    use super::limits::*;
    use event_wire::{Audience, MAX_EVENT_DATA, MAX_READERS};

    fn round(event: Event, to: &[u64]) -> Audience {
        let packed = event.pack(to).unwrap();
        let (audience, body) = event_wire::unpack(&packed).unwrap();
        let (_, index, data) = event_wire::unpack_body(body).unwrap();
        assert_eq!(index, event.index());
        assert!(data.len() <= MAX_EVENT_DATA, "{} bytes", data.len());
        assert_eq!(Event::unpack(index, data), Some(event));
        audience
    }

    #[test]
    fn the_largest_of_each_event_fits_an_event_and_reads_back() {
        let to: Vec<u64> = (1..=MAX_RECIPIENTS as u64).collect();
        let mail = Mail { id: u64::MAX, from: 7, sent: 1, expires: 2, size: EVENT_INLINE_BODY as u32, body: vec![9; EVENT_INLINE_BODY] };
        assert_eq!(round(Event::Mail(mail), &to), Audience::Accounts(to));
        let acked = Acked { account: 7, ids: (0..MAX_ACK as u64).collect() };
        assert_eq!(round(Event::Acked(acked), &[1, 2, 3]), Audience::Accounts(vec![7]), "to its account alone, whatever was given");
        let readers: Vec<u64> = (1..=MAX_SIGNAL_READERS as u64).collect();
        assert!(readers.len() <= MAX_READERS);
        assert_eq!(round(Event::Signal(Signal { from: 7, data: vec![1; MAX_SIGNAL] }), &readers), Audience::Accounts(readers));
    }

    #[test]
    fn the_largest_room_events_fit_an_event_and_each_has_its_readers() {
        let longest = "n".repeat(ROOM_NAME_MAX);
        let largest = RoomChanged {
            name: longest.clone(),
            present: true,
            title: "t".repeat(MAX_TITLE),
            description: "d".repeat(MAX_DESCRIPTION),
            picture: vec![1; PICTURE_LEN],
            accent: HUES - 1,
            owner: 9,
            private: false,
            announce: true,
            slow: MAX_SLOW,
            timer: MAX_TIMER,
            keep_kind: crate::history::KEEP_COUNT,
            keep_n: MAX_KEEP_COUNT,
            newcomer_kind: crate::history::NEWCOMER_LAST,
            newcomer_n: MAX_KEEP_COUNT,
            requests: true,
            defaults: crate::permissions::ALL,
            invite: crate::invite::OWNER,
            epoch: u32::MAX,
            created: u32::MAX,
            keeper: 7,
            members: u32::MAX,
            admins: MAX_ADMINS,
            bans: u32::MAX,
        };
        let size = Event::RoomChanged(largest.clone()).data().len();
        println!("ROOM-CHANGED-BYTES {size} of {MAX_EVENT_DATA}");
        assert!(size <= 512, "{size} bytes: a quarter of what an event may carry");
        assert!(MAX_EVENT_DATA >= 4 * 512);
        // Whatever readers are given, a room event goes to everybody.
        assert_eq!(round(Event::RoomChanged(largest), &[1, 2]), Audience::Public);
        assert_eq!(round(Event::RoomChanged(RoomChanged { name: longest.clone(), ..Default::default() }), &[]), Audience::Public);
        let joined = Event::RoomMember(RoomMember { name: longest.clone(), account: 7, joined: true, members: u32::MAX });
        assert!(joined.data().len() <= 64, "{} bytes: the event of every join is small", joined.data().len());
        assert_eq!(round(joined, &[1]), Audience::Public);
        assert_eq!(round(Event::RoomAdmin(RoomAdmin { name: longest.clone(), account: 7, rights: crate::rights::ALL, title: "t".repeat(MAX_ADMIN_TITLE), admins: MAX_ADMINS }), &[1]), Audience::Public);
        assert_eq!(round(Event::RoomBan(RoomBan { name: longest.clone(), account: 7, banned: true, until: u32::MAX, members: 3, bans: 9 }), &[1]), Audience::Public);
        assert_eq!(round(Event::RoomMute(RoomMute { name: longest.clone(), account: 7, muted: true, until: u32::MAX }), &[1]), Audience::Public);
        assert_eq!(round(Event::RoomRequest(RoomRequest { name: longest.clone(), account: 7, waiting: true }), &[1]), Audience::Public);
        assert_eq!(round(Event::RoomLink(RoomLink { name: longest.clone(), id: vec![2; LINK_ID_LEN], used: u32::MAX, revoked: true }), &[1]), Audience::Public);
        // A private room's: the room and the kind, nothing of whom.
        let hint = Event::RoomHint(RoomHint { name: longest.clone(), kind: index::ROOM_BAN });
        assert!(hint.data().len() <= 48, "{}", hint.data().len());
        assert_eq!(round(hint, &[1]), Audience::Public);
        // An account's own standing: to it alone, whatever was given.
        assert_eq!(round(Event::RoomStanding(RoomStanding { name: longest.clone(), account: 7 }), &[1, 2, 3]), Audience::Accounts(vec![7]));
        assert_eq!(round(Event::RoomStanding(RoomStanding { name: longest, account: 7 }), &[]), Audience::Accounts(vec![7]));
    }

    #[test]
    fn rights_permissions_history_limits_and_log_kinds_are_what_the_design_says() {
        use crate::{history::*, log, permissions, rights};
        assert_eq!((rights::INFO, rights::DELETE, rights::BAN, rights::INVITE, rights::PIN, rights::TOPICS, rights::ADMINS), (1, 2, 4, 8, 16, 32, 64));
        assert_eq!((rights::ALL, rights::MODERATOR), (127, 14));
        assert!(rights::within(rights::BAN, rights::MODERATOR) && !rights::within(rights::ADMINS, rights::MODERATOR) && rights::within(0, 0) && !rights::within(rights::MODERATOR, rights::BAN));
        assert_eq!((permissions::TEXT, permissions::MEDIA, permissions::PIN, permissions::ALL, permissions::NEW_ROOM), (1, 2, 8, 11, 3));
        assert_eq!((crate::invite::MEMBERS, crate::invite::ADMINS, crate::invite::OWNER, crate::invite::NEW_ROOM), (0, 1, 2, 1));
        assert!(crate::invite::a_choice(0) && crate::invite::a_choice(2) && !crate::invite::a_choice(3));
        assert!(a_keep(KEEP_ALL, 0) && a_keep(KEEP_DAYS, 1) && a_keep(KEEP_DAYS, MAX_KEEP_DAYS) && a_keep(KEEP_COUNT, MAX_KEEP_COUNT));
        assert!(!a_keep(KEEP_ALL, 1) && !a_keep(KEEP_DAYS, 0) && !a_keep(KEEP_DAYS, MAX_KEEP_DAYS + 1) && !a_keep(KEEP_COUNT, 0) && !a_keep(3, 0));
        assert!(a_newcomer(NEWCOMER_NOTHING, 0) && a_newcomer(NEWCOMER_LAST, 1) && a_newcomer(NEWCOMER_ALL_KEPT, 0));
        assert!(!a_newcomer(NEWCOMER_NOTHING, 1) && !a_newcomer(NEWCOMER_LAST, 0) && !a_newcomer(NEWCOMER_ALL_KEPT, 5) && !a_newcomer(3, 0));
        for (at, kind) in log::Kind::ALL.iter().enumerate() {
            assert_eq!((*kind as u8 as usize, log::Kind::of(at as u8)), (at, Some(*kind)));
        }
        assert_eq!(log::Kind::of(20), None);
        assert_eq!(log::held("x".repeat(300)).len(), MAX_DETAIL);
        assert_eq!(log::held(format!("{}{}", "x".repeat(199), "\u{e9}")).len(), 199, "cut at a character");
    }

    #[test]
    fn a_link_join_digest_names_the_room_and_the_joiner() {
        use crate::{link_join_digest, link_key_spki, LinkJoin, LINK_DOMAIN};
        let digest = link_join_digest("lobby", 7);
        assert_eq!(digest, link_join_digest("lobby", 7));
        assert!(digest != link_join_digest("lobby", 8) && digest != link_join_digest("lobbz", 7));
        // What is hashed is pssz of the record, the words first.
        let message = psio::to_pssz(&LinkJoin { domain: LINK_DOMAIN.to_string(), room: "lobby".to_string(), account: 7 });
        assert_eq!(psio::from_pssz::<LinkJoin>(&message).unwrap().domain, "chat room link");
        println!("LINK-JOIN-DIGEST lobby/7 {}", psio::hex::to_hex_lower(&digest));
        let key = link_key_spki(&[2; LINK_ID_LEN]);
        assert_eq!((key.len(), key[1] as usize, key[21] as usize), (56, 54, 34));
    }

    #[test]
    fn a_room_name_is_3_to_32_small_letters_digits_and_hyphens_that_begin_with_a_letter() {
        let longest = "abcdefghijklmnopqrstuvwxyz-01234";
        assert_eq!((longest.len(), ROOM_NAME_MAX, ROOM_NAME_MIN), (32, 32, 3));
        for good in ["abc", "a-b", "a1b", "a12", "psibase-developers", "the-long-name-of-a-room", "x-1-y-2", "everyone", longest] {
            assert!(a_room_name(good), "{good}");
        }
        let too_long = format!("{longest}a");
        for bad in [
            "", "a", "ab", too_long.as_str(), "1ab", "-ab", "9lives", "ab-", "abc-", "a--b", "a---b", "Abc", "aBc", "ABC", "a_b", "a.b", "a b", " abc", "abc ", "a:b", "a/b", "caf\u{e9}", "abc\0", "a\0c", "abc\n",
            "\u{430}\u{431}\u{432}",
        ] {
            assert!(!a_room_name(bad), "{bad:?}");
        }
        // The network's own room has a name of the same form (and no other rule keeps it apart).
        assert!(a_room_name(crate::DEFAULT_ROOM));
        // The order of rooms is the order of their names' bytes: a name sorts before every name it begins.
        let mut names = vec!["music-box", "music", "mus", "musicians", "music2", "art"];
        names.sort();
        assert_eq!(names, ["art", "mus", "music", "music-box", "music2", "musicians"]);
    }

    #[test]
    fn a_picture_is_a_content_id_of_files_or_nothing_and_a_line_has_no_control_character() {
        let mut id = vec![9u8; PICTURE_LEN];
        id[..4].copy_from_slice(&[1, 0x55, 0x12, 0x20]);
        assert!(a_picture(&[]) && a_picture(&id));
        id[1] = 0x70;
        assert!(a_picture(&id));
        for (at, byte) in [(0, 0), (1, 0x71), (2, 0x13), (3, 0x21)] {
            let mut bad = id.clone();
            bad[at] = byte;
            assert!(!a_picture(&bad), "{at}");
        }
        assert!(!a_picture(&id[..35]) && !a_picture(&[id.clone(), vec![0]].concat()) && !a_picture(&[1]));
        assert!(one_line("") && one_line("A room, with words: caf\u{e9} \u{1f600}"));
        assert!(!one_line("two\nlines") && !one_line("a\ttab") && !one_line("\r") && !one_line("\u{7f}") && !one_line("nul\0"));
    }

    #[test]
    fn a_mail_or_a_signal_to_nobody_is_not_an_event() {
        assert_eq!(Event::Mail(Mail::default()).pack(&[]), None);
        assert_eq!(Event::Signal(Signal::default()).pack(&[]), None);
        assert_eq!(Event::unpack(9, &[]), None);
    }
}
