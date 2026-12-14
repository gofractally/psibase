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
/// with the service's own account (`chat`) as its creator and first admin.
/// Nobody joins or leaves it on chain: who is in it is who is connected,
/// which no table holds, so its `members` is always 0 and it has no place
/// in the featured order. Its bans, its admins, its description and its
/// accent are kept as any room's. The title and picture a client shows for
/// it are the network's own name and logo (read from Branding when shown):
/// the row's `title` and `picture` are stored and not shown.
pub const DEFAULT_ROOM: &str = "everyone";

/// The bounds of the service's inputs and what it keeps.
pub mod limits {
    /// A public key: a compressed SEC1 point of P-256 (`02` or `03`, then x).
    pub const KEY_LEN: usize = 33;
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
    /// The most admins of a room, its creator among them.
    pub const MAX_ADMINS: usize = 16;
    /// The most accounts banned from one room.
    pub const MAX_BANS: u32 = 1024;
    /// The most membership and ban rows `closeRoom` removes with the room.
    pub const CLOSE_SWEEP: u32 = 64;
    /// The most rows of a closed room one `sweepRoom` removes.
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
        picture.is_empty()
            || (picture.len() == PICTURE_LEN
                && picture[0] == 1
                && (picture[1] == 0x55 || picture[1] == 0x70)
                && picture[2] == 0x12
                && picture[3] == 0x20)
    }

    /// Text of one line: no control character.
    pub fn one_line(text: &str) -> bool {
        !text.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
    }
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
        pub const KEYS_CHANGED: u8 = 0;
        pub const MAIL: u8 = 1;
        pub const ACKED: u8 = 2;
        pub const SIGNAL: u8 = 3;
        pub const ROOM_CHANGED: u8 = 4;
        pub const ROOM_MEMBER: u8 = 5;
        pub const ROOM_BAN: u8 = 6;
        pub const ROOM_MEMBERSHIP: u8 = 7;
    }

    /// An account set its chat keys: the whole new row of the key
    /// directory, except the time. To everybody: the directory is public.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct KeysChanged {
        pub account: Account,
        pub version: u32,
        pub enc_key: Vec<u8>,
        pub sign_key: Vec<u8>,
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

    /// A room was made, changed or closed: its whole new row, as the
    /// queries give it (`room`), or `present` false and nothing else for a
    /// room that is gone (and then it is gone from every list: of rooms, of
    /// its members and bans, and of the rooms an account joined). To
    /// everybody: the registry is public. `name`: the room's name, as text
    /// (in every room event). `keeper` 0: none.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomChanged {
        pub name: String,
        pub present: bool,
        pub title: String,
        pub description: String,
        pub picture: Vec<u8>,
        pub accent: u16,
        pub creator: Account,
        pub admins: Vec<Account>,
        pub public: bool,
        pub created: u32,
        pub keeper: Account,
        pub members: u32,
        pub bans: u32,
    }

    /// `account` joined (or left) the room `name`, which now has `members`
    /// members. To everybody: a public room's members are public. Small,
    /// since it is the event of every join.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomMember {
        pub name: String,
        pub account: Account,
        pub joined: bool,
        pub members: u32,
    }

    /// `account` was banned from the room `name` (or the ban was lifted).
    /// A banned account is no member any more: it is gone from the room's
    /// members if it was one, and `members` and `bans` are the room's
    /// counts after it. To everybody: a member's client refuses a banned
    /// author's lines from here on.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomBan {
        pub name: String,
        pub account: Account,
        pub banned: bool,
        pub members: u32,
        pub bans: u32,
    }

    /// The room `name` is now among the rooms `account` joined, or no
    /// longer. To that account only: its own list (`myRooms`), whichever
    /// device made the change.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
    pub struct RoomMembership {
        pub name: String,
        pub account: Account,
        pub joined: bool,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Event {
        KeysChanged(KeysChanged),
        Mail(Mail),
        Acked(Acked),
        Signal(Signal),
        RoomChanged(RoomChanged),
        RoomMember(RoomMember),
        RoomBan(RoomBan),
        RoomMembership(RoomMembership),
    }

    impl Event {
        pub fn index(&self) -> u8 {
            match self {
                Event::KeysChanged(_) => index::KEYS_CHANGED,
                Event::Mail(_) => index::MAIL,
                Event::Acked(_) => index::ACKED,
                Event::Signal(_) => index::SIGNAL,
                Event::RoomChanged(_) => index::ROOM_CHANGED,
                Event::RoomMember(_) => index::ROOM_MEMBER,
                Event::RoomBan(_) => index::ROOM_BAN,
                Event::RoomMembership(_) => index::ROOM_MEMBERSHIP,
            }
        }

        /// The event's data: its record, as pssz.
        pub fn data(&self) -> Vec<u8> {
            match self {
                Event::KeysChanged(e) => psio::to_pssz(e),
                Event::Mail(e) => psio::to_pssz(e),
                Event::Acked(e) => psio::to_pssz(e),
                Event::Signal(e) => psio::to_pssz(e),
                Event::RoomChanged(e) => psio::to_pssz(e),
                Event::RoomMember(e) => psio::to_pssz(e),
                Event::RoomBan(e) => psio::to_pssz(e),
                Event::RoomMembership(e) => psio::to_pssz(e),
            }
        }

        /// The event a body carries (`event_wire::unpack_body` gives the
        /// index and the data); none for an index or data that is not ours.
        pub fn unpack(index: u8, data: &[u8]) -> Option<Event> {
            Some(match index {
                index::KEYS_CHANGED => Event::KeysChanged(psio::from_pssz(data).ok()?),
                index::MAIL => Event::Mail(psio::from_pssz(data).ok()?),
                index::ACKED => Event::Acked(psio::from_pssz(data).ok()?),
                index::SIGNAL => Event::Signal(psio::from_pssz(data).ok()?),
                index::ROOM_CHANGED => Event::RoomChanged(psio::from_pssz(data).ok()?),
                index::ROOM_MEMBER => Event::RoomMember(psio::from_pssz(data).ok()?),
                index::ROOM_BAN => Event::RoomBan(psio::from_pssz(data).ok()?),
                index::ROOM_MEMBERSHIP => Event::RoomMembership(psio::from_pssz(data).ok()?),
                _ => return None,
            })
        }

        /// The record the node's `emitEvent` takes. Who may read is a part
        /// of each kind and cannot be forgotten: a key change is public,
        /// an acknowledgement goes to its account alone, and a mail or a
        /// signal goes to `to` (its recipients), which is not used for the
        /// others. A room's row, its members and its bans are public; an
        /// account's own list of rooms goes to it alone. None for a mail
        /// or a signal to nobody: a live event that nobody is sent did
        /// nothing.
        pub fn pack(&self, to: &[Account]) -> Option<Vec<u8>> {
            let audience = match self {
                Event::KeysChanged(_)
                | Event::RoomChanged(_)
                | Event::RoomMember(_)
                | Event::RoomBan(_) => Audience::Public,
                Event::Acked(e) => Audience::of(&[e.account]),
                Event::RoomMembership(e) => Audience::of(&[e.account]),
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
        let key = vec![2u8; KEY_LEN];
        assert_eq!(
            round(
                Event::KeysChanged(KeysChanged {
                    account: 5,
                    version: u32::MAX,
                    enc_key: key.clone(),
                    sign_key: key
                }),
                &[]
            ),
            Audience::Public
        );
        let to: Vec<u64> = (1..=MAX_RECIPIENTS as u64).collect();
        let mail = Mail {
            id: u64::MAX,
            from: 7,
            sent: 1,
            expires: 2,
            size: EVENT_INLINE_BODY as u32,
            body: vec![9; EVENT_INLINE_BODY],
        };
        assert_eq!(round(Event::Mail(mail), &to), Audience::Accounts(to));
        let acked = Acked {
            account: 7,
            ids: (0..MAX_ACK as u64).collect(),
        };
        assert_eq!(
            round(Event::Acked(acked), &[1, 2, 3]),
            Audience::Accounts(vec![7]),
            "to its account alone, whatever was given"
        );
        let readers: Vec<u64> = (1..=MAX_SIGNAL_READERS as u64).collect();
        assert!(readers.len() <= MAX_READERS);
        assert_eq!(
            round(
                Event::Signal(Signal {
                    from: 7,
                    data: vec![1; MAX_SIGNAL]
                }),
                &readers
            ),
            Audience::Accounts(readers)
        );
    }

    #[test]
    fn the_largest_room_events_fit_an_event_and_each_has_its_readers() {
        let largest = RoomChanged {
            name: "n".repeat(ROOM_NAME_MAX),
            present: true,
            title: "t".repeat(MAX_TITLE),
            description: "d".repeat(MAX_DESCRIPTION),
            picture: vec![1; PICTURE_LEN],
            accent: HUES - 1,
            creator: 9,
            admins: (1..=MAX_ADMINS as u64).collect(),
            public: true,
            created: u32::MAX,
            keeper: 7,
            members: u32::MAX,
            bans: MAX_BANS,
        };
        let size = Event::RoomChanged(largest.clone()).data().len();
        println!("ROOM-CHANGED-BYTES {size} of {MAX_EVENT_DATA}");
        assert!(
            size <= 512,
            "{size} bytes: a quarter of what an event may carry"
        );
        assert!(MAX_EVENT_DATA >= 4 * 512);
        // Whatever readers are given, a room's row, members and bans go to everybody.
        assert_eq!(
            round(Event::RoomChanged(largest), &[1, 2]),
            Audience::Public
        );
        let longest = "n".repeat(ROOM_NAME_MAX);
        assert_eq!(
            round(
                Event::RoomChanged(RoomChanged {
                    name: longest.clone(),
                    ..Default::default()
                }),
                &[]
            ),
            Audience::Public
        );
        let joined = Event::RoomMember(RoomMember {
            name: longest.clone(),
            account: 7,
            joined: true,
            members: u32::MAX,
        });
        assert!(
            joined.data().len() <= 64,
            "{} bytes: the event of every join is small",
            joined.data().len()
        );
        assert_eq!(round(joined, &[1]), Audience::Public);
        assert_eq!(
            round(
                Event::RoomBan(RoomBan {
                    name: longest.clone(),
                    account: 7,
                    banned: true,
                    members: 3,
                    bans: MAX_BANS
                }),
                &[1]
            ),
            Audience::Public
        );
        // An account's own list of rooms: to it alone, whatever was given.
        assert_eq!(
            round(
                Event::RoomMembership(RoomMembership {
                    name: longest.clone(),
                    account: 7,
                    joined: true
                }),
                &[1, 2, 3]
            ),
            Audience::Accounts(vec![7])
        );
        assert_eq!(
            round(
                Event::RoomMembership(RoomMembership {
                    name: longest,
                    account: 7,
                    joined: false
                }),
                &[]
            ),
            Audience::Accounts(vec![7])
        );
    }

    #[test]
    fn a_room_name_is_3_to_32_small_letters_digits_and_hyphens_that_begin_with_a_letter() {
        let longest = "abcdefghijklmnopqrstuvwxyz-01234";
        assert_eq!((longest.len(), ROOM_NAME_MAX, ROOM_NAME_MIN), (32, 32, 3));
        for good in [
            "abc",
            "a-b",
            "a1b",
            "a12",
            "psibase-developers",
            "the-long-name-of-a-room",
            "x-1-y-2",
            "everyone",
            longest,
        ] {
            assert!(a_room_name(good), "{good}");
        }
        let too_long = format!("{longest}a");
        for bad in [
            "",
            "a",
            "ab",
            too_long.as_str(),
            "1ab",
            "-ab",
            "9lives",
            "ab-",
            "abc-",
            "a--b",
            "a---b",
            "Abc",
            "aBc",
            "ABC",
            "a_b",
            "a.b",
            "a b",
            " abc",
            "abc ",
            "a:b",
            "a/b",
            "caf\u{e9}",
            "abc\0",
            "a\0c",
            "abc\n",
            "\u{430}\u{431}\u{432}",
        ] {
            assert!(!a_room_name(bad), "{bad:?}");
        }
        // The network's own room has a name of the same form (and no other rule keeps it apart).
        assert!(a_room_name(crate::DEFAULT_ROOM));
        // The order of rooms is the order of their names' bytes: a name sorts before every name it begins.
        let mut names = vec!["music-box", "music", "mus", "musicians", "music2", "art"];
        names.sort();
        assert_eq!(
            names,
            ["art", "mus", "music", "music-box", "music2", "musicians"]
        );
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
        assert!(
            !a_picture(&id[..35])
                && !a_picture(&[id.clone(), vec![0]].concat())
                && !a_picture(&[1])
        );
        assert!(one_line("") && one_line("A room, with words: caf\u{e9} \u{1f600}"));
        assert!(
            !one_line("two\nlines")
                && !one_line("a\ttab")
                && !one_line("\r")
                && !one_line("\u{7f}")
                && !one_line("nul\0")
        );
    }

    #[test]
    fn a_mail_or_a_signal_to_nobody_is_not_an_event() {
        assert_eq!(Event::Mail(Mail::default()).pack(&[]), None);
        assert_eq!(Event::Signal(Signal::default()).pack(&[]), None);
        assert_eq!(Event::unpack(9, &[]), None);
    }
}
