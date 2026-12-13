//! Chat on chain.
//!
//! Messages are sealed by their sender's client and opened by their
//! readers' clients; the chain never sees a message. It keeps two things:
//!
//! - NO KEYS. An account's keys in Chat are derived by anybody from the
//!   key roots the account published (the service `key-roots`), so this
//!   service keeps no key directory and asks nobody whether an account has
//!   one: it stores opaque bytes for the accounts named, and the sender
//!   pays for them. (A client holds what is written for an account with
//!   no roots on the sender's device; mail that nobody can open is only
//!   bytes its sender paid for, kept until it expires.) The table that was
//!   the directory (number 0) is retired: `cleanup` deletes its rows.
//! - MAIL: a sealed, opaque body for recipients who may be away, kept until
//!   every recipient has acknowledged it or its time has run out, whichever
//!   is first. Only a recipient can acknowledge; nobody can read another's.
//! - nothing of a SIGNAL: it is emitted as a live event to its readers and
//!   stored nowhere.
//!
//! STORAGE. A mail is a small head (who, when, the recipients who have not
//! acknowledged yet), its body in a row of its own (so that an
//! acknowledgement rewrites the head only), one inbox row for each
//! recipient who has not acknowledged, and its place in the order of
//! expiry (the head's second key). Whoever removes rows is credited the
//! storage they free: a recipient who acknowledges the last copy, a sender
//! whose `send` clears expired mail first, anybody who calls `sweep`.
//!
//! THE REGISTRY OF ROOMS (ROOMS-DESIGN.md). A room's GOVERNMENT is here and
//! its lines never are. A room is a row keyed by its name (unique text of 3
//! to 32 small letters, digits and hyphens, so the rooms lie in the order
//! of their names): what it says of itself, its one OWNER, whether it is
//! PRIVATE, its modes, and counts. Beside it, each keyed by room and
//! account so that no list rewrites the room: its ADMINS (each a set of
//! rights and a title), its MEMBERS (public rooms only: a private room's
//! member list is never on chain), its BANS and MUTES (each with who, and
//! until when), its invite LINKS (a public key each, never the secret),
//! the REQUESTS to join that wait, and its ADMIN LOG (the last 1,024
//! governing actions; whoever writes one more removes the oldest).
//!
//! WHO MAY DO WHAT. The owner holds every right and has no admin row; only
//! the owner hands the room over, makes it private or public, or closes
//! it. An admin holds the rights of its row (`wire::rights`), and each
//! action names the one right it needs. The rule for naming admins is at
//! `setAdmin`. A ban or a mute that has ended binds nobody; its row stays
//! until anybody sweeps it.
//!
//! WHO PAYS. Whoever writes a row pays for it, and whoever removes a row
//! is credited what it held: the one who unbans, unmutes, approves, denies,
//! admits, leaves or sweeps, and the writer of the log entry that pushes
//! the oldest out. That is the chain's own accounting (a transaction is
//! settled for the net of what it stored and freed); nothing here pays
//! anybody back.
//!
//! THE NETWORK'S OWN ROOM (`wire::DEFAULT_ROOM`). One name is reserved and
//! its row is made by `init`, which the package's install runs as this
//! service's account: nobody can take the name first, and the room's owner
//! is the service's own account (`chat`). So what is done to that room as
//! its owner (its admins, and through them its bans and its words) is done
//! by whoever controls the account `chat`: the party that can replace this
//! service's code, which on a network booted from the packages is the
//! network's governance. Its title and picture are EMPTY and stay so: a
//! view shows the network's name and logo, read from Branding when shown.
//! Everybody is in that room and no row says so: `joinRoom`, `joinByLink`
//! and `leaveRoom` refuse it, its `members` is 0, it has no links and no
//! requests, no place in the featured order, and it is never closed, made
//! private or handed over. Everything else is as for any room.
//!
//! EXPIRY. Nothing runs by itself on a chain, so an expired mail is in the
//! tables until an action removes it. It is not readable in the meantime:
//! the queries refuse a row whose time has passed (`r-chat`).
//!
//! EVERY INPUT IS BOUNDED (`limits`), and each bound is checked before the
//! action does anything else. No action walks more rows than a stated
//! bound: `send` removes at most 2 expired mails
//! (each at most 34 rows) and writes at most 35 rows; `ack` touches at most
//! 64 mails; `sweep` at most 32. A room's name is at most 32 bytes, held to
//! its form before anything is read by it. Of the room actions, `makeLink`
//! reads at most 65 link rows, `sweepRoom` removes at most 64 rows (and
//! reads at most 65 link rows), and every other one touches a fixed
//! handful: the room, the rows of one account, one log entry written and
//! at most one removed.

pub use chat_wire as wire;
pub use chat_wire::{events, limits};

/// Whether a mail that expires at `expires` is gone at `now`: to the
/// queries, and for the actions that clear.
pub fn expired(expires: u32, now: u32) -> bool {
    expires <= now
}

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    // RETIRED table numbers: left out of the schema, their rows deleted by `cleanup`. None is declared again
    // (a number could come back only empty, or with the type it had).
    // - 0 was the key directory.
    // - 5, 6, 7, 8 were the first rooms registry (RoomTable with a creator and a list of admins, MemberTable,
    //   BanTable, FeaturedTable). The registry of ROOMS-DESIGN.md has other rows and other indexes, so its
    //   tables have numbers of their own (9 to 17) and nothing of the old rows is read: the network's own room
    //   is made again by `init` (the package's postinstall), every other room of that registry is gone.
    // (`pub`: the action `cleanup`, in the service's module, sweeps by this list.)
    pub const RETIRED_TABLES: &[u16] = &[0, 5, 6, 7, 8];

    /// The id of the last mail stored: one row.
    #[table(name = "CounterTable", index = 1)]
    #[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Counter {
        pub last: u64,
    }
    impl Counter {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A mail, without its body. `to`: the recipients that have not
    /// acknowledged it yet, at most 32; the mail is removed with the last.
    #[table(name = "MailTable", index = 2)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct MailHead {
        pub id: u64,
        pub from: AccountNumber,
        /// The time of the block that stored it, in seconds.
        pub sent: u32,
        /// From this time on it is gone to every query, and may be removed.
        pub expires: u32,
        /// The bytes of its body.
        pub size: u32,
        pub to: Vec<AccountNumber>,
    }
    impl MailHead {
        #[primary_key]
        fn pk(&self) -> u64 {
            self.id
        }

        /// The order mails expire in.
        #[secondary_key(1)]
        fn by_expiry(&self) -> (u32, u64) {
            (self.expires, self.id)
        }
    }

    /// A mail's sealed body: opaque to the chain.
    #[table(name = "BodyTable", index = 3)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct MailBody {
        #[primary_key]
        pub id: u64,
        pub body: Vec<u8>,
    }

    /// An account's unacknowledged mail, by id: a fact that is its key.
    #[table(name = "InboxTable", index = 4)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Inbox {
        pub to: AccountNumber,
        pub id: u64,
    }
    impl Inbox {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u64) {
            (self.to, self.id)
        }
    }

    /// A room of the registry. Public (a private room's row too: what is
    /// private about it is its lines, its key and who is in it).
    #[table(name = "RoomTable", index = 9)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Room {
        /// Unique: 3 to 32 of `a` to `z`, the digits and `-`, a letter
        /// first, no `-` last, no two together (`limits::a_room_name`).
        /// The key: the rooms lie in the order of their names' bytes, and
        /// the names that begin alike are one range.
        pub name: String,
        /// 1 to 64 bytes, one line. (Empty for the network's own room.)
        pub title: String,
        /// At most 160 bytes, one line.
        pub description: String,
        /// The binary content id (36 bytes) of a file kept in Files; empty: none.
        pub picture: Vec<u8>,
        /// A hue, 0 to 359.
        pub accent: u16,
        /// One account. It holds every right, always, and has no admin row.
        pub owner: AccountNumber,
        /// A private room keeps no member rows: who is in it is off chain.
        pub private: bool,
        /// Announcement mode: only the owner and admins speak.
        pub announce: bool,
        /// Slow mode: seconds between a member's lines, 0 (off) to 3,600.
        pub slow: u32,
        /// The timer of self-deleting lines: 0 (off), or 5 seconds to 4 weeks.
        pub timer: u32,
        /// How much history the room keeps (`wire::history`): all, `keep_n`
        /// days, or `keep_n` lines.
        pub keep_kind: u8,
        pub keep_n: u32,
        /// How much of it one who joins is given: nothing, the last
        /// `newcomer_n` lines, or all that is kept.
        pub newcomer_kind: u8,
        pub newcomer_n: u32,
        /// An invite-only (private) room: whether one who is not invited
        /// may ask (`joinRoom`), and wait for an approval. Never of a
        /// public room: anybody joins it.
        pub requests: bool,
        /// What a member who is not an admin may do (`wire::permissions`).
        pub defaults: u32,
        /// An invite-only (private) room: who may invite (`wire::invite`).
        /// The owner sets it. Of a public room it says nothing: anybody joins.
        pub invite: u8,
        /// A private room: the number of its key. One more with every ban.
        pub epoch: u32,
        /// The time of the block that made it, in seconds.
        pub created: u32,
        /// The rows of `MemberTable` for this room. (0 for the network's
        /// own room. Of a private room: the rows left from when it was
        /// public, which `sweepRoom` removes; a query says 0.)
        pub members: u32,
        /// The rows of `AdminTable` for this room, at most 64.
        pub admins: u16,
        /// The rows of `BanTable` for this room, expired ones among them
        /// until they are swept.
        pub bans: u32,
        /// The admin log holds the entries `log_first` up to (not with)
        /// `log_next`: at most 1,024.
        pub log_next: u64,
        pub log_first: u64,
        /// An account that undertakes to stay online and relay. Stored;
        /// nothing on chain acts on it.
        pub keeper: Option<AccountNumber>,
        /// Closed: gone to every action but `sweepRoom` and to every
        /// query. The row is the last of the room's rows to be swept, and
        /// until then the name cannot be used again.
        pub closed: bool,
    }
    impl Room {
        #[primary_key]
        fn pk(&self) -> String {
            self.name.clone()
        }

        /// The rooms an account owns, in the order of their names.
        #[secondary_key(1)]
        fn by_owner(&self) -> (AccountNumber, String) {
            (self.owner, self.name.clone())
        }
    }

    /// `account` is an admin of `room` with `rights` (`wire::rights`, never
    /// 0) and a title of at most 32 bytes, named by `by` at `at`. Public.
    #[table(name = "AdminTable", index = 10)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Admin {
        pub room: String,
        pub account: AccountNumber,
        pub rights: u32,
        pub title: String,
        pub by: AccountNumber,
        pub at: u32,
    }
    impl Admin {
        #[primary_key]
        fn pk(&self) -> (String, AccountNumber) {
            (self.room.clone(), self.account)
        }

        /// The rooms an account is an admin of, in the order of their names.
        #[secondary_key(1)]
        fn by_account(&self) -> (AccountNumber, String) {
            (self.account, self.room.clone())
        }
    }

    /// `account` joined `room` at `at`. PUBLIC rooms only. Public.
    #[table(name = "MemberTable", index = 11)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Member {
        pub room: String,
        pub account: AccountNumber,
        pub at: u32,
    }
    impl Member {
        #[primary_key]
        fn pk(&self) -> (String, AccountNumber) {
            (self.room.clone(), self.account)
        }

        /// The rooms an account joined, in the order of their names.
        #[secondary_key(1)]
        fn by_account(&self) -> (AccountNumber, String) {
            (self.account, self.room.clone())
        }
    }

    /// `account` is banned from `room` by `by`, until `until` (none: with
    /// no end). From `until` on the ban binds nobody, and the row can be
    /// swept by anybody. Public.
    #[table(name = "BanTable", index = 12)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Ban {
        pub room: String,
        pub account: AccountNumber,
        pub by: AccountNumber,
        /// At most 160 bytes, one line.
        pub reason: String,
        pub until: Option<u32>,
        pub at: u32,
    }
    impl Ban {
        #[primary_key]
        fn pk(&self) -> (String, AccountNumber) {
            (self.room.clone(), self.account)
        }

        /// A room's bans in the order they end (those with no end first).
        #[secondary_key(1)]
        fn by_end(&self) -> (String, Option<u32>, AccountNumber) {
            (self.room.clone(), self.until, self.account)
        }
    }

    /// `account` is muted in `room` by `by` until `until`: as a ban's row.
    #[table(name = "MuteTable", index = 13)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Mute {
        pub room: String,
        pub account: AccountNumber,
        pub by: AccountNumber,
        pub until: u32,
        pub at: u32,
    }
    impl Mute {
        #[primary_key]
        fn pk(&self) -> (String, AccountNumber) {
            (self.room.clone(), self.account)
        }

        #[secondary_key(1)]
        fn by_end(&self) -> (String, u32, AccountNumber) {
            (self.room.clone(), self.until, self.account)
        }
    }

    /// An invite link of `room`. `id` is the link's PUBLIC key (33 bytes,
    /// a compressed secp256k1 point); its secret is never on chain. It lets
    /// in whoever shows the key's signature naming them (`joinByLink`),
    /// until `expires`, `limit` times, unless `revoked`. Public.
    #[table(name = "LinkTable", index = 14)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Link {
        pub room: String,
        pub id: Vec<u8>,
        pub by: AccountNumber,
        /// At most 32 bytes, one line.
        pub label: String,
        pub expires: Option<u32>,
        pub limit: Option<u32>,
        pub used: u32,
        pub revoked: bool,
        pub at: u32,
    }
    impl Link {
        #[primary_key]
        fn pk(&self) -> (String, Vec<u8>) {
            (self.room.clone(), self.id.clone())
        }
    }

    /// `account` asks to join `room` and waits. `link`: the id of the link
    /// it came by (a private room's link join), or empty. Public.
    #[table(name = "RequestTable", index = 15)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Request {
        pub room: String,
        pub account: AccountNumber,
        pub link: Vec<u8>,
        pub at: u32,
    }
    impl Request {
        #[primary_key]
        fn pk(&self) -> (String, AccountNumber) {
            (self.room.clone(), self.account)
        }

        /// The rooms an account asks to join, in the order of their names.
        #[secondary_key(1)]
        fn by_account(&self) -> (AccountNumber, String) {
            (self.account, self.room.clone())
        }
    }

    /// An entry of a room's admin log: who (`actor`) did what (`kind`:
    /// `wire::log::Kind`) to whom (`subject`) when (`at`, the block's
    /// time), with a short `detail` in the form the kind gives. Public.
    #[table(name = "LogTable", index = 16)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct LogEntry {
        pub room: String,
        pub seq: u64,
        pub at: u32,
        pub actor: AccountNumber,
        pub kind: u8,
        pub subject: Option<AccountNumber>,
        pub detail: String,
    }
    impl LogEntry {
        #[primary_key]
        fn pk(&self) -> (String, u64) {
            (self.room.clone(), self.seq)
        }
    }

    /// A room's place in the featured order, which is the order of this
    /// key: most members first, then newest, then by name. One row for
    /// each PUBLIC room that is open, but the network's own (which is in
    /// no order: a client shows it first by itself), replaced when the
    /// room's `members` changes.
    #[table(name = "FeaturedTable", index = 17)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Featured {
        /// `u32::MAX` less the room's `members`.
        pub fewer: u32,
        /// `u32::MAX` less the room's `created`.
        pub older: u32,
        pub name: String,
    }
    impl Featured {
        #[primary_key]
        fn pk(&self) -> (u32, u32, String) {
            (self.fewer, self.older, self.name.clone())
        }
    }
}

/// A room's place in the featured order.
pub fn featured(members: u32, created: u32, name: &str) -> tables::Featured {
    tables::Featured { fewer: u32::MAX - members, older: u32::MAX - created, name: name.to_string() }
}

/// The place a room has in the featured order, if it has one: a public
/// room that is open, and not the network's own.
pub fn place(room: &tables::Room) -> Option<tables::Featured> {
    (!room.private && !room.closed && !the_default_room(&room.name)).then(|| featured(room.members, room.created, &room.name))
}

/// Whether a ban or a mute that ends at `until` (none: never) binds at `now`.
pub fn binds(until: Option<u32>, now: u32) -> bool {
    until.is_none_or(|until| until > now)
}

/// Whether a link is neither revoked nor expired at `now`.
pub fn link_live(link: &tables::Link, now: u32) -> bool {
    !link.revoked && binds(link.expires, now)
}

/// Whether a link lets one more account in at `now`.
pub fn link_open(link: &tables::Link, now: u32) -> bool {
    link_live(link, now) && link.limit.is_none_or(|limit| link.used < limit)
}

/// Whether `name` is the network's own room's (`wire::DEFAULT_ROOM`).
pub fn the_default_room(name: &str) -> bool {
    name == chat_wire::DEFAULT_ROOM
}

#[psibase::service(name = "chat", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use chat_wire::events::{self, Event};
    use chat_wire::limits::*;
    use chat_wire::{history, invite, log, permissions, rights};
    use psibase::services::accounts::Wrapper as Accounts;
    use psibase::services::transact::Wrapper as Transact;
    use psibase::services::verify_k1;
    use psibase::*;

    /// The block's time, in seconds. One field of the header, read where it lies.
    fn now() -> u32 {
        let action = psio::to_pssz(&Transact::pack_from(get_service()).currentBlock());
        let header = get_result_bytes(call_or_abort(&action, 0));
        use psibase::BlockHeaderPsszAccessors;
        let time = psio::PsszView::<BlockHeader>::trusted(&header).time();
        let micros = i64::from_le_bytes(time.bytes()[..8].try_into().unwrap());
        (micros / 1_000_000) as u32
    }

    /// A live event: streamed to the pages that may read it, stored nowhere.
    fn emit(event: &Event, to: &[AccountNumber]) {
        let mut readers = [0u64; MAX_SIGNAL_READERS];
        let count = to.len().min(readers.len());
        for (reader, account) in readers.iter_mut().zip(to) {
            *reader = account.value;
        }
        if let Some(packed) = event.pack(&readers[..count]) {
            unsafe { native_raw::emitEvent(0, packed.as_ptr(), packed.len() as u32) }
        }
    }

    fn stored<E>(result: Result<(), E>) {
        if result.is_err() {
            abort_message("a row could not be stored");
        }
    }

    fn distinct(accounts: &[AccountNumber]) -> bool {
        accounts.iter().enumerate().all(|(at, account)| !accounts[..at].contains(account))
    }

    /// Removes up to `most` mails whose time has run out at `now`, the one
    /// that expired first first: head, body, and the inbox rows of the
    /// recipients who never acknowledged. How many it removed.
    fn clear_expired(now: u32, most: u32) -> u32 {
        let mails = MailTable::new();
        let bodies = BodyTable::new();
        let inboxes = InboxTable::new();
        let mut cleared = 0;
        while cleared < most {
            let first = mails.get_index::<(u32, u64)>(1).range(..=(now, u64::MAX)).next();
            let Some(head) = first else { break };
            for to in &head.to {
                inboxes.erase(&(*to, head.id));
            }
            bodies.erase(&head.id);
            mails.remove(&head);
            cleared += 1;
        }
        cleared
    }

    // ------------------------------------------------------------ rooms

    const NO_ROOM: &str = "no such room";
    const EVERYONE: &str = "everyone is in this room";
    const OWNER_ONLY: &str = "the owner only";

    /// Whether the network has an account of this name. The rooms ask it
    /// of an account that somebody ELSE names to a standing no member row
    /// vouches for (an admin, a new owner): a room is not handed to a name
    /// that is nobody's. NO KEYS are asked for, here or anywhere: an
    /// account's keys in Chat derive from the key roots it published
    /// (`key-roots`), which is for the clients to read; an account with no
    /// roots is, to this service, an account like any other.
    fn an_account(account: AccountNumber) -> bool {
        account.value != 0 && Accounts::call().exists(account)
    }

    type RoomAccount = (String, AccountNumber);

    fn of_room(room: &str) -> std::ops::RangeInclusive<RoomAccount> {
        (room.to_string(), AccountNumber::MIN)..=(room.to_string(), AccountNumber::MAX)
    }

    /// A room event: of a public room what changed, of a private room the
    /// room and the kind only.
    fn tell(room: &Room, event: Event) {
        if room.private {
            emit(&Event::RoomHint(events::RoomHint { name: room.name.clone(), kind: event.index() }), &[]);
        } else {
            emit(&event, &[]);
        }
    }

    fn tell_row(room: &Room) {
        let event = events::RoomChanged {
            name: room.name.clone(),
            present: true,
            title: room.title.clone(),
            description: room.description.clone(),
            picture: room.picture.clone(),
            accent: room.accent,
            owner: room.owner.value,
            private: room.private,
            announce: room.announce,
            slow: room.slow,
            timer: room.timer,
            keep_kind: room.keep_kind,
            keep_n: room.keep_n,
            newcomer_kind: room.newcomer_kind,
            newcomer_n: room.newcomer_n,
            requests: room.requests,
            defaults: room.defaults,
            invite: room.invite,
            epoch: room.epoch,
            created: room.created,
            keeper: room.keeper.map_or(0, |keeper| keeper.value),
            members: room.members,
            admins: room.admins,
            bans: room.bans,
        };
        tell(room, Event::RoomChanged(event));
    }

    fn tell_admin(room: &Room, account: AccountNumber, rights: u32, title: &str) {
        tell(room, Event::RoomAdmin(events::RoomAdmin { name: room.name.clone(), account: account.value, rights, title: title.to_string(), admins: room.admins }));
    }

    fn tell_member(room: &Room, account: AccountNumber, joined: bool) {
        tell(room, Event::RoomMember(events::RoomMember { name: room.name.clone(), account: account.value, joined, members: room.members }));
    }

    fn tell_request(room: &Room, account: AccountNumber, waiting: bool) {
        tell(room, Event::RoomRequest(events::RoomRequest { name: room.name.clone(), account: account.value, waiting }));
    }

    fn tell_link(room: &Room, link: &Link) {
        tell(room, Event::RoomLink(events::RoomLink { name: room.name.clone(), id: link.id.clone(), used: link.used, revoked: link.revoked }));
    }

    /// To `account` alone: what it is to the room changed.
    fn tell_standing(room: &Room, account: AccountNumber) {
        emit(&Event::RoomStanding(events::RoomStanding { name: room.name.clone(), account: account.value }), &[]);
    }

    /// What a room says of itself, held to its bounds: before anything is
    /// read. The network's own room has no title and no picture of its own.
    fn check_words(name: &str, title: &str, description: &str, picture: &[u8], accent: u16) {
        if crate::the_default_room(name) {
            if !title.is_empty() || !picture.is_empty() {
                abort_message("the network's room has no title or picture of its own: it is shown with the network's");
            }
        } else if title.is_empty() || title.len() > MAX_TITLE || !one_line(title) {
            abort_message("a title is 1 to 64 bytes on one line");
        }
        if description.len() > MAX_DESCRIPTION || !one_line(description) {
            abort_message("a description is at most 160 bytes on one line");
        }
        if !a_picture(picture) {
            abort_message("a picture is a content id of 36 bytes, or none");
        }
        if accent >= HUES {
            abort_message("an accent is a hue, 0 to 359");
        }
    }

    fn a_link_id(id: &[u8]) -> bool {
        id.len() == LINK_ID_LEN && (id[0] == 2 || id[0] == 3)
    }

    /// The open room of this name. (Text that can be no room's name is the
    /// name of no room: nothing is read for it. A closed room is no room.)
    fn room_of(rooms: &RoomTable, name: &String) -> Room {
        if !a_room_name(name) {
            abort_message(NO_ROOM);
        }
        match rooms.get_index_pk().get(name) {
            Some(room) if !room.closed => room,
            _ => abort_message(NO_ROOM),
        }
    }

    /// Stores a room, and its place in the featured order if that changed
    /// from `was` (its members changed, or it stopped or began to be listed).
    fn save(rooms: &RoomTable, was: Option<Featured>, room: &Room) {
        let is = crate::place(room);
        if was != is {
            let order = FeaturedTable::new();
            if let Some(was) = &was {
                order.remove(was);
            }
            if let Some(is) = &is {
                stored(order.put(is));
            }
        }
        stored(rooms.put(room));
    }

    /// The rights `account` holds in the room: all of them for the owner,
    /// its admin row's for an admin, none for anybody else.
    fn rights_of(room: &Room, account: AccountNumber) -> u32 {
        if room.owner == account {
            return rights::ALL;
        }
        AdminTable::new().get_index_pk().get(&(room.name.clone(), account)).map_or(0, |row| row.rights)
    }

    /// The sender's rights, `right` among them: or the action is refused.
    fn need(room: &Room, right: u32) -> u32 {
        let held = rights_of(room, get_sender());
        if held & right == 0 {
            abort_message(&format!("this needs the {} right: the owner, or an admin who holds it", rights::word(right)));
        }
        held
    }

    fn owner_only(room: &Room) {
        if room.owner != get_sender() {
            abort_message(OWNER_ONLY);
        }
    }

    /// WHO INVITES. Every action of an invitation comes here: a link made
    /// or revoked, a request approved, denied or admitted, requests turned
    /// on or off.
    ///
    /// A PUBLIC room has none of them: any account of the network joins
    /// it by itself (`joinRoom`) unless it is banned, and the ban is what
    /// keeps somebody out.
    ///
    /// AN INVITE-ONLY (private) room: whom the owner's choice names
    /// (`Room.invite`). `OWNER`: the owner alone. `ADMINS`: the owner, or
    /// an admin with the invite right. `MEMBERS`: on chain the same as
    /// `ADMINS`. The chain keeps no member list of such a room and cannot
    /// tell a member from a stranger, so it gives a plain account nothing
    /// to do here under any choice: no stranger makes a link row, lets
    /// anybody in or removes anybody's request. What `MEMBERS` changes is
    /// off chain: the members' devices accept the room's key passed on by
    /// a plain member (ROOMS-DESIGN.md 7 and 11.21).
    fn need_invite(room: &Room) {
        if !room.private {
            abort_message("a public room is joined by anybody: it has no invite links and no requests");
        }
        if room.invite == invite::OWNER {
            if room.owner != get_sender() {
                abort_message("in this room only the owner invites");
            }
        } else {
            need(room, rights::INVITE);
        }
    }

    /// THE RULE FOR ADMINS, the part about another's row: the owner, or a
    /// holder of ADMINS who holds every right the other admin holds, may
    /// change or remove that admin (and so ban or mute it).
    fn could_remove(room: &Room, sender: AccountNumber, held: u32, theirs: u32) -> bool {
        room.owner == sender || (held & rights::ADMINS != 0 && rights::within(theirs, held))
    }

    fn banned(room: &str, account: AccountNumber, now: u32) -> bool {
        BanTable::new().get_index_pk().get(&(room.to_string(), account)).is_some_and(|ban| crate::binds(ban.until, now))
    }

    /// One more entry of the room's admin log; with it the room has more
    /// than it keeps, the oldest goes (and whoever wrote this one is
    /// credited its storage). The caller stores the room.
    fn log(room: &mut Room, now: u32, kind: log::Kind, subject: Option<AccountNumber>, detail: String) {
        let entries = LogTable::new();
        stored(entries.put(&LogEntry { room: room.name.clone(), seq: room.log_next, at: now, actor: get_sender(), kind: kind as u8, subject, detail: log::held(detail) }));
        room.log_next += 1;
        if room.log_next - room.log_first > MAX_LOG {
            entries.erase(&(room.name.clone(), room.log_first));
            room.log_first += 1;
        }
    }

    fn new_room(name: String, title: String, description: String, picture: Vec<u8>, accent: u16, private: bool, keeper: Option<AccountNumber>, now: u32) -> Room {
        Room {
            name,
            title,
            description,
            picture,
            accent,
            owner: get_sender(),
            private,
            announce: false,
            slow: 0,
            timer: 0,
            keep_kind: history::KEEP_ALL,
            keep_n: 0,
            newcomer_kind: history::NEWCOMER_ALL_KEPT,
            newcomer_n: 0,
            requests: false,
            defaults: permissions::NEW_ROOM,
            invite: invite::NEW_ROOM,
            epoch: private as u32,
            created: now,
            members: 0,
            admins: 0,
            bans: 0,
            log_next: 0,
            log_first: 0,
            keeper,
            closed: false,
        }
    }

    /// Takes `account` out of a room's members, if it is one.
    fn unmember(room: &mut Room, account: AccountNumber) -> bool {
        let members = MemberTable::new();
        let Some(row) = members.get_index_pk().get(&(room.name.clone(), account)) else { return false };
        members.remove(&row);
        room.members -= 1;
        true
    }

    /// Removes `account`'s request to join, if it has one.
    fn unrequest(room: &Room, account: AccountNumber) -> Option<Request> {
        let requests = RequestTable::new();
        let row = requests.get_index_pk().get(&(room.name.clone(), account))?;
        requests.remove(&row);
        Some(row)
    }

    fn enter(room: &mut Room, account: AccountNumber, now: u32) {
        let Some(count) = room.members.checked_add(1) else { abort_message("the room is full") };
        stored(MemberTable::new().put(&Member { room: room.name.clone(), account, at: now }));
        room.members = count;
    }

    /// Makes the network's own room (`wire::DEFAULT_ROOM`) if it is not
    /// there: the one room whose name nobody can take, public, owned by
    /// this service's account, with no members (everybody is in it, and no
    /// row says so), no place in the featured order and an EMPTY title: a
    /// view shows the network's own name and logo there, read from
    /// Branding when shown. This service's account only; the package's
    /// install runs it (`postinstall`). Done once: with the room there it
    /// does nothing, whatever was changed since.
    #[action]
    fn init() {
        if get_sender() != get_service() {
            abort_message("the chat account only");
        }
        let rooms = RoomTable::new();
        let name = chat_wire::DEFAULT_ROOM.to_string();
        if rooms.get_index_pk().get(&name).is_some() {
            return;
        }
        let now = now();
        let mut room = new_room(name, String::new(), String::new(), Vec::new(), 0, false, None, now);
        log(&mut room, now, log::Kind::Created, None, "private=0".to_string());
        stored(rooms.put(&room));
        tell_row(&room);
    }

    /// Makes the room `name`: a name no room has, 3 to 32 of `a` to `z`,
    /// the digits and `-`, a letter first, no `-` last and no two together
    /// (and not the one name that is the network's own room's). The
    /// sender pays for the rows and is the room's
    /// owner, and of a public room the first member. `title`: 1 to 64
    /// bytes; `description`: at most 160; both one line. `picture`: the
    /// binary content id (36 bytes) of a file kept in Files, or empty.
    /// `accent`: a hue, 0 to 359. `private` (to people: INVITE-ONLY): no member list is kept on
    /// chain, its key is number 1, and who may invite is the owner and
    /// the admins with the invite right until the owner says otherwise
    /// (`setInvite`). Not private: PUBLIC, any account joins by itself. `keeper`: an account, or none
    /// (stored as given; nothing on chain acts on it).
    ///
    /// The name of a closed room cannot be used again until every row of
    /// that room has been removed (`sweepRoom`): no old ban, admin or
    /// member attaches to a new room.
    #[action]
    fn createRoom(name: String, title: String, description: String, picture: Vec<u8>, accent: u16, private: bool, keeper: Option<AccountNumber>) {
        if !a_room_name(&name) {
            abort_message("a room name is 3 to 32 of a-z, 0-9 and -, a letter first, no - last or doubled");
        }
        if crate::the_default_room(&name) {
            abort_message("room name is reserved");
        }
        check_words(&name, &title, &description, &picture, accent);
        let owner = get_sender();
        let rooms = RoomTable::new();
        match rooms.get_index_pk().get(&name) {
            Some(room) if room.closed => abort_message("room name is being cleared: sweepRoom first"),
            Some(_) => abort_message("room name is taken"),
            None => {}
        }
        let now = now();
        let mut room = new_room(name, title, description, picture, accent, private, keeper, now);
        if !private {
            enter(&mut room, owner, now);
        }
        log(&mut room, now, log::Kind::Created, None, format!("private={}", private as u8));
        save(&rooms, None, &room);
        tell_row(&room);
        if !private {
            tell_member(&room, owner, true);
        }
        tell_standing(&room, owner);
    }

    /// Changes what the room says of itself: all of it, as in
    /// `createRoom`. [INFO]. (Of the network's own room the title and the
    /// picture stay empty; its description and accent are its own.)
    #[action]
    fn editRoom(name: String, title: String, description: String, picture: Vec<u8>, accent: u16) {
        check_words(&name, &title, &description, &picture, accent);
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        need(&room, rights::INFO);
        room.title = title;
        room.description = description;
        room.picture = picture;
        room.accent = accent;
        let detail = room.title.clone();
        log(&mut room, now(), log::Kind::Edited, None, detail);
        stored(rooms.put(&room));
        tell_row(&room);
    }

    /// Sets the room's modes, all of them: announcement mode, slow mode (0
    /// to 3,600 seconds), what members may do (`wire::permissions`), the
    /// timer of self-deleting lines (0, or 5 seconds to 4 weeks), and the
    /// two history limits, each a kind and a number (`wire::history`).
    /// [INFO]. The chain keeps them; the devices that carry lines obey them.
    #[action]
    fn setModes(name: String, announce: bool, slow: u32, defaults: u32, timer: u32, keepKind: u8, keepN: u32, newcomerKind: u8, newcomerN: u32) {
        if slow > MAX_SLOW {
            abort_message("slow mode is at most 3600 seconds");
        }
        if defaults & !permissions::ALL != 0 {
            abort_message("member permissions are the bits 1, 2 and 8");
        }
        if timer != 0 && !(MIN_TIMER..=MAX_TIMER).contains(&timer) {
            abort_message("a timer is off (0), or 5 seconds to 4 weeks");
        }
        if !history::a_keep(keepKind, keepN) {
            abort_message("history is kept whole (0, 0), for 1 to 3650 days (1, n) or up to 1 to 1000000 lines (2, n)");
        }
        if !history::a_newcomer(newcomerKind, newcomerN) {
            abort_message("a newcomer is given nothing (0, 0), the last 1 to 1000000 lines (1, n) or all that is kept (2, 0)");
        }
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        need(&room, rights::INFO);
        room.announce = announce;
        room.slow = slow;
        room.defaults = defaults;
        room.timer = timer;
        room.keep_kind = keepKind;
        room.keep_n = keepN;
        room.newcomer_kind = newcomerKind;
        room.newcomer_n = newcomerN;
        let detail = format!("announce={} slow={slow} defaults={defaults} timer={timer} keep={keepKind}:{keepN} newcomer={newcomerKind}:{newcomerN}", announce as u8);
        log(&mut room, now(), log::Kind::Modes, None, detail);
        stored(rooms.put(&room));
        tell_row(&room);
    }

    /// AN INVITE-ONLY ROOM: whether one who is not invited may ask to
    /// join (`joinRoom`) and wait for an approval. Who invites
    /// (`need_invite`). Requests that wait when it is turned off go on
    /// waiting until they are approved or denied. A public room has no
    /// requests: anybody joins it.
    #[action]
    fn setRequests(name: String, on: bool) {
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        need_invite(&room);
        if room.requests == on {
            abort_message(if on { "requests are on already" } else { "requests are off already" });
        }
        room.requests = on;
        log(&mut room, now(), log::Kind::Requests, None, format!("on={}", on as u8));
        stored(rooms.put(&room));
        tell_row(&room);
    }

    /// WHO MAY INVITE into this invite-only room (`wire::invite`): any
    /// member (0), the owner and the admins with the invite right (1, a
    /// new room's), or the owner alone (2). THE OWNER, and nobody else:
    /// not an admin with every right. Of a public room there is nothing
    /// to say: anybody joins it.
    ///
    /// What the chain holds people to is in `need_invite`. `MEMBERS` (0)
    /// is a word to the members' devices and changes nothing an account
    /// can do on chain.
    #[action]
    fn setInvite(name: String, who: u8) {
        if !invite::a_choice(who) {
            abort_message("who may invite is 0 (any member), 1 (the owner and admins with the invite right) or 2 (the owner only)");
        }
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        owner_only(&room);
        if !room.private {
            abort_message("a public room is joined by anybody: nobody invites");
        }
        if room.invite == who {
            abort_message("that is who may invite already");
        }
        room.invite = who;
        log(&mut room, now(), log::Kind::Invite, None, format!("who={who}"));
        stored(rooms.put(&room));
        tell_row(&room);
    }

    /// Makes a public room invite-only (private), or an invite-only one
    /// public. The owner.
    ///
    /// PUBLIC TO INVITE-ONLY: the member list stops being kept. No member
    /// row is written from here on, the rows there are go as they are
    /// swept (`sweepRoom`, by anybody), the room leaves the featured
    /// order, and its key's number (`epoch`) goes up by one. Refused while
    /// a link or a request of an earlier invite-only time is left, so that
    /// no old link opens the room again.
    ///
    /// INVITE-ONLY TO PUBLIC: the list starts with the owner alone, and
    /// requests are off; refused until the member rows of an earlier
    /// public time have all been swept, so that nobody is a member again
    /// by an old row. The links and the requests that wait are nothing to
    /// a public room: nobody comes by such a link, one who asked joins by
    /// itself (and its request goes with that), and `sweepRoom` removes
    /// them all. The network's own room stays public.
    #[action]
    fn setPrivate(name: String, private: bool) {
        if crate::the_default_room(&name) {
            abort_message("the network's room is public");
        }
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        owner_only(&room);
        if room.private == private {
            abort_message(if private { "the room is invite-only already" } else { "the room is public already" });
        }
        let was = crate::place(&room);
        let now = now();
        // (Told as what the room was: a room that is private from here on
        // says so in the clear once, with its last public row.)
        if private {
            if links_of(&LinkTable::new(), &name).first().is_some() || RequestTable::new().get_index_pk().range(of_room(&name)).next().is_some() {
                abort_message("links or requests of an earlier invite-only time are still being cleared: sweepRoom first");
            }
            room.private = true;
            room.epoch += 1;
            let detail = format!("private=1 epoch={}", room.epoch);
            log(&mut room, now, log::Kind::Private, None, detail);
            save(&rooms, was, &room);
            emit(&Event::RoomHint(events::RoomHint { name: room.name.clone(), kind: events::index::ROOM_CHANGED }), &[]);
        } else {
            if room.members != 0 {
                abort_message("the old member list is still being cleared: sweepRoom first");
            }
            room.private = false;
            room.requests = false;
            let owner = room.owner;
            enter(&mut room, owner, now);
            let detail = format!("private=0 epoch={}", room.epoch);
            log(&mut room, now, log::Kind::Private, None, detail);
            save(&rooms, was, &room);
            tell_row(&room);
            tell_member(&room, room.owner, true);
        }
    }

    /// Makes `account` an admin of the room with `rights` (bits of
    /// `wire::rights`) and `title` (at most 32 bytes, one line), changes
    /// the admin it is, or with `rights` 0 removes it. [ADMINS], within
    /// THE RULE:
    ///
    /// - the owner names, changes and removes any admin;
    /// - another holder of ADMINS gives only rights it holds itself, and
    ///   changes or removes only an admin ALL of whose rights it holds;
    /// - nobody changes its own row (`resign` gives it up).
    ///
    /// So a moderator (delete, ban, invite: no ADMINS) names nobody, and
    /// no admin makes another stronger than itself. The owner has no row:
    /// it holds every right. An admin is an account of the network, is not banned,
    /// and of a public room is a member (the network's own room has no
    /// members: any account). A room has at most 64 admins.
    #[action]
    fn setAdmin(name: String, account: AccountNumber, rights: u32, title: String) {
        if rights & !rights::ALL != 0 {
            abort_message("rights are the bits 1 to 64");
        }
        if title.len() > MAX_ADMIN_TITLE || !one_line(&title) {
            abort_message("an admin's title is at most 32 bytes on one line");
        }
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        let sender = get_sender();
        let held = need(&room, rights::ADMINS);
        if account == sender {
            abort_message(if room.owner == sender { "the owner holds every right and has no admin row" } else { "nobody changes its own rights: resign gives them up" });
        }
        if account == room.owner {
            abort_message("the owner holds every right and has no admin row");
        }
        if !rights::within(rights, held) {
            abort_message("an admin gives only rights it holds itself");
        }
        let admins = AdminTable::new();
        let row = admins.get_index_pk().get(&(name.clone(), account));
        if row.as_ref().is_some_and(|row| !could_remove(&room, sender, held, row.rights)) {
            abort_message("that admin holds a right you do not: only an admin who holds all of its rights changes or removes it");
        }
        let now = now();
        if rights == 0 {
            let Some(row) = row else { abort_message("not an admin") };
            admins.remove(&row);
            room.admins -= 1;
            log(&mut room, now, log::Kind::AdminRemoved, Some(account), String::new());
        } else {
            if row.is_none() {
                if !an_account(account) {
                    abort_message("no such account");
                }
                if banned(&name, account, now) {
                    abort_message("a banned account is not made an admin: lift the ban first");
                }
                if !room.private && !crate::the_default_room(&name) && MemberTable::new().get_index_pk().get(&(name.clone(), account)).is_none() {
                    abort_message("an admin of a public room is a member of it");
                }
                if room.admins >= MAX_ADMINS {
                    abort_message("a room has at most 64 admins");
                }
                room.admins += 1;
            }
            stored(admins.put(&Admin { room: name.clone(), account, rights, title: title.clone(), by: sender, at: now }));
            log(&mut room, now, log::Kind::AdminSet, Some(account), format!("rights={rights} {title}"));
        }
        stored(rooms.put(&room));
        tell_admin(&room, account, rights, &title);
        tell_standing(&room, account);
    }

    /// The sender gives up its admin row. An admin.
    #[action]
    fn resign(name: String) {
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        let sender = get_sender();
        let admins = AdminTable::new();
        let Some(row) = admins.get_index_pk().get(&(name.clone(), sender)) else { abort_message("not an admin") };
        admins.remove(&row);
        room.admins -= 1;
        log(&mut room, now(), log::Kind::Resigned, Some(sender), String::new());
        stored(rooms.put(&room));
        tell_admin(&room, sender, 0, "");
        tell_standing(&room, sender);
    }

    /// Makes `to` the room's owner. The owner, who from then on is a plain
    /// member (of a private room: nothing on chain). `to` is an account of
    /// the network, is not banned, and of a public room is a member already; if it was
    /// an admin its row goes (the owner has none).
    ///
    /// The network's own room is not handed over: it is owned by this
    /// service's account. (OPEN DECISION of the network's owner,
    /// ROOMS-DESIGN.md 11.1: whether it should be, and to whom. Until it is
    /// ruled, whoever acts as `chat` names its admins and nothing more.)
    #[action]
    fn handOver(name: String, to: AccountNumber) {
        if crate::the_default_room(&name) {
            abort_message("the network's room is not handed over");
        }
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        owner_only(&room);
        let old = room.owner;
        if to == old {
            abort_message("already the owner");
        }
        if !an_account(to) {
            abort_message("no such account");
        }
        let now = now();
        if banned(&name, to, now) {
            abort_message("the new owner is banned: lift the ban first");
        }
        if !room.private && MemberTable::new().get_index_pk().get(&(name.clone(), to)).is_none() {
            abort_message("the new owner must be a member of the room");
        }
        let admins = AdminTable::new();
        if let Some(row) = admins.get_index_pk().get(&(name.clone(), to)) {
            admins.remove(&row);
            room.admins -= 1;
        }
        room.owner = to;
        log(&mut room, now, log::Kind::HandedOver, Some(to), String::new());
        stored(rooms.put(&room));
        tell_row(&room);
        tell_standing(&room, old);
        tell_standing(&room, to);
    }

    /// Who a ban or a mute may be of: not the sender, never the owner, and
    /// an admin only for a sender who could remove that admin. The admin's
    /// row, if `account` has one.
    fn may_restrain(room: &Room, held: u32, account: AccountNumber, owner: &str, admin: &str) -> Option<Admin> {
        let sender = get_sender();
        if account == sender {
            abort_message("not yourself");
        }
        if account == room.owner {
            abort_message(owner);
        }
        let row = AdminTable::new().get_index_pk().get(&(room.name.clone(), account));
        if row.as_ref().is_some_and(|row| !could_remove(room, sender, held, row.rights)) {
            abort_message(admin);
        }
        row
    }

    /// Bans `account` from the room, with a `reason` (at most 160 bytes,
    /// one line) until `until` (a time after now; none: with no end). It
    /// cannot join, and it is a member, an admin and a requester no
    /// longer. A ban of an account banned already replaces that ban.
    /// [BAN]. Never of the owner, and of an admin only by one who could
    /// remove that admin (THE RULE of `setAdmin`). In a private room the
    /// key's number (`epoch`) goes up by one: every device stops sending
    /// under the old key.
    #[action]
    fn ban(name: String, account: AccountNumber, reason: String, until: Option<u32>) {
        if reason.len() > MAX_REASON || !one_line(&reason) {
            abort_message("a reason is at most 160 bytes on one line");
        }
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        let was = crate::place(&room);
        let held = need(&room, rights::BAN);
        let admin = may_restrain(&room, held, account, "the owner cannot be banned", "an admin is banned only by one who could remove that admin");
        let now = now();
        if until.is_some_and(|until| until <= now) {
            abort_message("a ban ends after now, or never");
        }
        if let Some(row) = &admin {
            AdminTable::new().remove(row);
            room.admins -= 1;
        }
        let bans = BanTable::new();
        match bans.get_index_pk().get(&(name.clone(), account)) {
            Some(old) => bans.remove(&old),
            None => {
                let Some(count) = room.bans.checked_add(1) else { abort_message("the ban list is full") };
                room.bans = count;
            }
        }
        stored(bans.put(&Ban { room: name.clone(), account, by: get_sender(), reason: reason.clone(), until, at: now }));
        let member = unmember(&mut room, account);
        let request = unrequest(&room, account).is_some();
        if room.private {
            room.epoch += 1;
        }
        let detail = format!("until={} epoch={} {reason}", until.unwrap_or(0), room.epoch);
        log(&mut room, now, log::Kind::Banned, Some(account), detail);
        save(&rooms, was, &room);
        if admin.is_some() {
            tell_admin(&room, account, 0, "");
        }
        if request {
            tell_request(&room, account, false);
        }
        tell(&room, Event::RoomBan(events::RoomBan { name: name.clone(), account: account.value, banned: true, until: until.unwrap_or(0), members: room.members, bans: room.bans }));
        let _ = member;
        tell_standing(&room, account);
    }

    /// Lifts the ban of `account` (one that has ended too: its row goes).
    /// [BAN]. Whoever lifts it is credited the row's storage.
    #[action]
    fn unban(name: String, account: AccountNumber) {
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        need(&room, rights::BAN);
        let bans = BanTable::new();
        let Some(row) = bans.get_index_pk().get(&(name.clone(), account)) else { abort_message("not banned") };
        bans.remove(&row);
        room.bans -= 1;
        log(&mut room, now(), log::Kind::Unbanned, Some(account), String::new());
        stored(rooms.put(&room));
        tell(&room, Event::RoomBan(events::RoomBan { name: name.clone(), account: account.value, banned: false, until: 0, members: room.members, bans: room.bans }));
        tell_standing(&room, account);
    }

    /// Mutes `account` in the room until `until` (a time after now): the
    /// devices that carry lines drop its lines. It stays what it is to the
    /// room. A mute of an account muted already replaces that mute. [BAN],
    /// with the limits of `ban`.
    #[action]
    fn mute(name: String, account: AccountNumber, until: u32) {
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        let held = need(&room, rights::BAN);
        may_restrain(&room, held, account, "the owner cannot be muted", "an admin is muted only by one who could remove that admin");
        let now = now();
        if until <= now {
            abort_message("a mute ends after now");
        }
        let mutes = MuteTable::new();
        if let Some(old) = mutes.get_index_pk().get(&(name.clone(), account)) {
            mutes.remove(&old);
        }
        stored(mutes.put(&Mute { room: name.clone(), account, by: get_sender(), until, at: now }));
        log(&mut room, now, log::Kind::Muted, Some(account), format!("until={until}"));
        stored(rooms.put(&room));
        tell(&room, Event::RoomMute(events::RoomMute { name: name.clone(), account: account.value, muted: true, until }));
        tell_standing(&room, account);
    }

    /// Lifts the mute of `account` (one that has ended too). [BAN].
    #[action]
    fn unmute(name: String, account: AccountNumber) {
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        need(&room, rights::BAN);
        let mutes = MuteTable::new();
        let Some(row) = mutes.get_index_pk().get(&(name.clone(), account)) else { abort_message("not muted") };
        mutes.remove(&row);
        log(&mut room, now(), log::Kind::Unmuted, Some(account), String::new());
        stored(rooms.put(&room));
        tell(&room, Event::RoomMute(events::RoomMute { name: name.clone(), account: account.value, muted: false, until: 0 }));
        tell_standing(&room, account);
    }

    fn links_of(links: &LinkTable, room: &str) -> Vec<Link> {
        let from = (room.to_string(), Vec::new());
        links.get_index_pk().range((std::ops::Bound::Included(from), std::ops::Bound::Unbounded)).take_while(|link| link.room == room).take(MAX_LINK_ROWS + 1).collect()
    }

    /// Makes an invite link of the room: `id` is the link's PUBLIC key (33
    /// bytes, a compressed secp256k1 point; its secret stays with whoever
    /// made it and whoever was given the link), `label` at most 32 bytes
    /// on one line, `expires` a time after now or none, `limit` how many
    /// may come by it (at least 1) or none. An invite-only room's, by who
    /// invites there (`need_invite`). A room has at most
    /// 32 links that are neither revoked nor expired (and at most 64 link
    /// rows: `sweepRoom` removes the ones that are over).
    #[action]
    fn makeLink(name: String, id: Vec<u8>, label: String, expires: Option<u32>, limit: Option<u32>) {
        if !a_link_id(&id) {
            abort_message("a link's id is a compressed secp256k1 public key: 33 bytes, the first 2 or 3");
        }
        if label.len() > MAX_LABEL || !one_line(&label) {
            abort_message("a link's label is at most 32 bytes on one line");
        }
        if limit == Some(0) {
            abort_message("a link lets in at least 1");
        }
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        need_invite(&room);
        let now = now();
        if expires.is_some_and(|expires| expires <= now) {
            abort_message("a link expires after now, or never");
        }
        let links = LinkTable::new();
        let all = links_of(&links, &name);
        if all.iter().any(|link| link.id == id) {
            abort_message("the room has this link already");
        }
        if all.iter().filter(|link| crate::link_live(link, now)).count() >= MAX_LINKS {
            abort_message("a room has at most 32 links in use: revoke one first");
        }
        if all.len() >= MAX_LINK_ROWS {
            abort_message("the room keeps too many links that are over: sweepRoom first");
        }
        let link = Link { room: name.clone(), id, by: get_sender(), label, expires, limit, used: 0, revoked: false, at: now };
        stored(links.put(&link));
        let detail = format!("id={} expires={} limit={} {}", psio::hex::to_hex_lower(&link.id), expires.unwrap_or(0), limit.unwrap_or(0), link.label);
        log(&mut room, now, log::Kind::LinkMade, None, detail);
        stored(rooms.put(&room));
        tell_link(&room, &link);
    }

    /// Revokes a link: nobody comes by it again. Its row stays, marked,
    /// until it is swept. Who invites (`need_invite`).
    #[action]
    fn revokeLink(name: String, id: Vec<u8>) {
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        need_invite(&room);
        let links = LinkTable::new();
        let Some(mut link) = links.get_index_pk().get(&(name.clone(), id)) else { abort_message("no such link") };
        if link.revoked {
            abort_message("this link is revoked already");
        }
        link.revoked = true;
        stored(links.put(&link));
        log(&mut room, now(), log::Kind::LinkRevoked, None, format!("id={}", psio::hex::to_hex_lower(&link.id)));
        stored(rooms.put(&room));
        tell_link(&room, &link);
    }

    /// The sender joins, or asks to. It must not be banned (a ban that
    /// has ended binds nobody).
    ///
    /// A PUBLIC room: any account of the network is a member from here
    /// on, by itself: no invitation, no request, nobody's approval. The
    /// ban is what keeps somebody out. AN INVITE-ONLY room with requests
    /// on: its request waits for whoever invites (the room's key travels
    /// sealed, off chain, once it is approved); with requests off it is
    /// joined by an invitation only. Nobody joins the network's own room:
    /// everybody is in it. Not in the admin log.
    #[action]
    fn joinRoom(name: String) {
        if crate::the_default_room(&name) {
            abort_message(EVERYONE);
        }
        let account = get_sender();
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        let now = now();
        if banned(&name, account, now) {
            abort_message("banned");
        }
        if !room.private && MemberTable::new().get_index_pk().get(&(name.clone(), account)).is_some() {
            abort_message("already a member");
        }
        if !room.private {
            let was = crate::place(&room);
            // (One who asked, or came by a link, while the room was invite-only.)
            let asked = unrequest(&room, account).is_some();
            enter(&mut room, account, now);
            save(&rooms, was, &room);
            if asked {
                tell_request(&room, account, false);
            }
            tell_member(&room, account, true);
        } else if room.requests {
            let requests = RequestTable::new();
            if requests.get_index_pk().get(&(name.clone(), account)).is_some() {
                abort_message("already asked: the request waits");
            }
            stored(requests.put(&Request { room: name.clone(), account, link: Vec::new(), at: now }));
            tell_request(&room, account, true);
        } else {
            abort_message("an invite-only room is joined by an invitation");
        }
        tell_standing(&room, account);
    }

    /// The sender comes by a link of an invite-only room: `id` names the link, `sig` is the
    /// signature by the link's key (ECDSA over secp256k1: r then s, 64
    /// bytes, s in the low half) of `wire::link_join_digest(name, sender)`.
    /// The signature names the joiner, and no secret is in the
    /// transaction: nobody who sees it can use the link for itself.
    ///
    /// The sender is not banned; the link is not
    /// revoked, not expired and not used up. Its `used` goes up by one,
    /// and a request marked with the link waits, which a device of one
    /// who invites answers by sealing the room's key to the joiner and
    /// calling `admit`. Not in the admin log. (A public room has no
    /// links: `joinRoom`.)
    ///
    /// The signature is checked by the chain's own service for the curve
    /// (`verify-k1`), which fails the transaction if it is not the key's.
    #[action]
    fn joinByLink(name: String, id: Vec<u8>, sig: Vec<u8>) {
        if !a_link_id(&id) {
            abort_message("a link's id is a compressed secp256k1 public key: 33 bytes, the first 2 or 3");
        }
        if sig.len() != LINK_SIG_LEN {
            abort_message("a link's signature is 64 bytes");
        }
        if crate::the_default_room(&name) {
            abort_message(EVERYONE);
        }
        let account = get_sender();
        let rooms = RoomTable::new();
        let room = room_of(&rooms, &name);
        if !room.private {
            abort_message("a public room is joined by anybody: joinRoom");
        }
        let now = now();
        if banned(&name, account, now) {
            abort_message("banned");
        }
        let links = LinkTable::new();
        let Some(mut link) = links.get_index_pk().get(&(name.clone(), id)) else { abort_message("no such link") };
        if link.revoked {
            abort_message("this link was revoked");
        }
        if !crate::binds(link.expires, now) {
            abort_message("this link has expired");
        }
        if !crate::link_open(&link, now) {
            abort_message("this link has been used up");
        }
        let requests = RequestTable::new();
        if requests.get_index_pk().get(&(name.clone(), account)).is_some() {
            abort_message("already asked: the request waits");
        }
        // The costly part last: everything cheaper has been refused.
        let claim = Claim { service: verify_k1::SERVICE, rawData: chat_wire::link_key_spki(&link.id) };
        verify_k1::Wrapper::call_to(claim.service).verifySys(chat_wire::link_join_digest(&name, account.value), claim, sig);

        link.used += 1;
        stored(links.put(&link));
        tell_link(&room, &link);
        stored(requests.put(&Request { room: name.clone(), account, link: link.id.clone(), at: now }));
        tell_request(&room, account, true);
        tell_standing(&room, account);
    }

    /// Approves `account`'s request to join an invite-only room: the
    /// request goes, and nothing else is written (the key travels sealed,
    /// off chain). Who invites (`need_invite`). Whoever approves is
    /// credited the request's storage.
    #[action]
    fn approve(name: String, account: AccountNumber) {
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        need_invite(&room);
        if unrequest(&room, account).is_none() {
            abort_message("no request of that account waits");
        }
        log(&mut room, now(), log::Kind::Approved, Some(account), String::new());
        stored(rooms.put(&room));
        tell_request(&room, account, false);
        tell_standing(&room, account);
    }

    /// Denies `account`'s request to join: it goes. Who invites
    /// (`need_invite`).
    #[action]
    fn deny(name: String, account: AccountNumber) {
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        need_invite(&room);
        if unrequest(&room, account).is_none() {
            abort_message("no request of that account waits");
        }
        log(&mut room, now(), log::Kind::Denied, Some(account), String::new());
        stored(rooms.put(&room));
        tell_request(&room, account, false);
        tell_standing(&room, account);
    }

    /// Removes `account`'s link-marked request once the room's key has
    /// been sent to it. Who invites (`need_invite`): never a plain
    /// account, whatever the room's `invite` says, for the chain cannot
    /// tell a member of an invite-only room from a stranger. It gives
    /// nobody the key and makes nobody a member: it removes the request.
    #[action]
    fn admit(name: String, account: AccountNumber) {
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        need_invite(&room);
        let requests = RequestTable::new();
        let Some(row) = requests.get_index_pk().get(&(name.clone(), account)) else { abort_message("no request of that account waits") };
        if row.link.is_empty() {
            abort_message("this request did not come by a link: approve or deny it");
        }
        requests.remove(&row);
        log(&mut room, now(), log::Kind::Admitted, Some(account), String::new());
        stored(rooms.put(&room));
        tell_request(&room, account, false);
        tell_standing(&room, account);
    }

    /// The sender leaves: its member row goes, and its request if one
    /// waits. An admin of a public room who leaves is an admin no longer
    /// (that is in the admin log; a leaving is not). The owner cannot
    /// leave: it hands the room over or closes it. Nobody leaves the
    /// network's own room (not showing it is a setting of the client's).
    #[action]
    fn leaveRoom(name: String) {
        if crate::the_default_room(&name) {
            abort_message(EVERYONE);
        }
        let account = get_sender();
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        if room.owner == account {
            abort_message("the owner cannot leave: hand the room over, or close it");
        }
        let was = crate::place(&room);
        let member = unmember(&mut room, account);
        let asked = unrequest(&room, account).is_some();
        if !member && !asked {
            abort_message("not a member, and no request waits");
        }
        let mut resigned = false;
        if member && !room.private {
            let admins = AdminTable::new();
            if let Some(row) = admins.get_index_pk().get(&(name.clone(), account)) {
                admins.remove(&row);
                room.admins -= 1;
                log(&mut room, now(), log::Kind::Resigned, Some(account), String::new());
                resigned = true;
            }
        }
        if member || resigned {
            save(&rooms, was, &room);
        }
        if resigned {
            tell_admin(&room, account, 0, "");
        }
        if asked {
            tell_request(&room, account, false);
        }
        if member && !room.private {
            tell_member(&room, account, false);
        }
        tell_standing(&room, account);
    }

    /// Closes the room: it is gone to every action but `sweepRoom` and to
    /// every query, at once. The owner. Its rows (the room's own last) go
    /// by `sweepRoom`, by anybody, and until the last is gone the name
    /// cannot be used for a new room. The network's own room is never
    /// closed, by anybody.
    #[action]
    fn closeRoom(name: String) {
        if crate::the_default_room(&name) {
            abort_message("the network's room is not closed");
        }
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        owner_only(&room);
        let was = crate::place(&room);
        room.closed = true;
        log(&mut room, now(), log::Kind::Closed, None, String::new());
        save(&rooms, was, &room);
        emit(&Event::RoomChanged(events::RoomChanged { name, ..Default::default() }), &[]);
    }

    /// Removes up to `n` (1 to 64) rows of the room that are over. Anybody;
    /// whoever sweeps is credited the storage the rows held.
    ///
    /// OF AN OPEN ROOM: bans and mutes that have ended (the earliest
    /// first); of an invite-only room, links that are revoked, expired or
    /// used up and were made more than a day ago, and the member rows
    /// left from when it was public; of a public room, every link and
    /// every request left from when it was invite-only. OF A CLOSED ROOM: every row, members
    /// first, then admins, bans, mutes, links, requests and the log, and
    /// last the room's own: then the name is free.
    #[action]
    fn sweepRoom(name: String, n: u8) {
        if n == 0 || n > MAX_ROOM_SWEEP {
            abort_message("1 to 64 rows are swept at a time");
        }
        if !a_room_name(&name) {
            abort_message(NO_ROOM);
        }
        let rooms = RoomTable::new();
        let Some(mut room) = rooms.get_index_pk().get(&name) else { abort_message(NO_ROOM) };
        let now = now();
        let mut left = n as u32;
        let members = MemberTable::new();
        let bans = BanTable::new();
        let mutes = MuteTable::new();
        let links = LinkTable::new();
        if room.closed {
            let admins = AdminTable::new();
            let requests = RequestTable::new();
            let entries = LogTable::new();
            while left > 0 {
                if let Some(row) = members.get_index_pk().range(of_room(&name)).next() {
                    members.remove(&row);
                } else if let Some(row) = admins.get_index_pk().range(of_room(&name)).next() {
                    admins.remove(&row);
                } else if let Some(row) = bans.get_index_pk().range(of_room(&name)).next() {
                    bans.remove(&row);
                } else if let Some(row) = mutes.get_index_pk().range(of_room(&name)).next() {
                    mutes.remove(&row);
                } else if let Some(row) = links_of(&links, &name).first() {
                    links.remove(row);
                } else if let Some(row) = requests.get_index_pk().range(of_room(&name)).next() {
                    requests.remove(&row);
                } else if let Some(row) = entries.get_index_pk().range((name.clone(), 0)..=(name.clone(), u64::MAX)).next() {
                    entries.remove(&row);
                } else {
                    rooms.remove(&room);
                    break;
                }
                left -= 1;
            }
            return;
        }
        let ended = || (name.clone(), 0, AccountNumber::MIN)..=(name.clone(), now, AccountNumber::MAX);
        let bans_ended = || (name.clone(), Some(0), AccountNumber::MIN)..=(name.clone(), Some(now), AccountNumber::MAX);
        while left > 0 {
            let Some(row) = bans.get_index::<(String, Option<u32>, AccountNumber)>(1).range(bans_ended()).next() else { break };
            bans.remove(&row);
            room.bans -= 1;
            left -= 1;
        }
        while left > 0 {
            let Some(row) = mutes.get_index::<(String, u32, AccountNumber)>(1).range(ended()).next() else { break };
            mutes.remove(&row);
            left -= 1;
        }
        if left > 0 {
            for link in links_of(&links, &name) {
                if left > 0 && (!room.private || (!crate::link_open(&link, now) && link.at.saturating_add(LINK_KEPT) <= now)) {
                    links.remove(&link);
                    left -= 1;
                }
            }
        }
        let mut told = Vec::new();
        if !room.private {
            let requests = RequestTable::new();
            while left > 0 {
                let Some(row) = requests.get_index_pk().range(of_room(&name)).next() else { break };
                requests.remove(&row);
                told.push(row.account);
                left -= 1;
            }
        }
        while left > 0 && room.private && room.members > 0 {
            let Some(row) = members.get_index_pk().range(of_room(&name)).next() else { break };
            members.remove(&row);
            room.members -= 1;
            left -= 1;
        }
        if left < n as u32 {
            stored(rooms.put(&room));
            tell_row(&room);
        }
        // (Each whose request went is told that what it is to the room changed.)
        for account in told {
            tell_request(&room, account, false);
            tell_standing(&room, account);
        }
    }

    // THE RECORD of what was done to a room is its admin log, a table
    // (`LogTable`): the last 1,024 governing actions of each room, read by
    // pql like everything else. No history event is declared.

    // -------------------------------------------------- the retired tables

    /// Deletes up to `max` keys of this service's RETIRED tables
    /// (`RETIRED_TABLES`: the key directory, table 0, and the first rooms
    /// registry, tables 5 to 8, which the schema no longer declares) and
    /// says how many it deleted. Anybody. It asks no
    /// other service: where nothing is left under those numbers it deletes
    /// nothing and writes nothing. Whoever calls is credited the storage
    /// the deleted rows free, as for any delete.
    #[action]
    fn cleanup(max: u32) -> u32 {
        psibase_retire::sweep_tables(RETIRED_TABLES, max)
    }

    // ------------------------------------------------------------- mail

    /// Stores a sealed mail for `to` (1 to 32 accounts, each once; the
    /// sender may be one of them), to be kept for `ttl`
    /// seconds (0: 30 days; otherwise a minute to 30 days). Its id. Before
    /// it stores anything it removes up to 2 mails whose time has run out.
    #[action]
    fn send(to: Vec<AccountNumber>, ttl: u32, body: Vec<u8>) -> u64 {
        if to.is_empty() || to.len() > MAX_RECIPIENTS {
            abort_message("a mail has 1 to 32 recipients");
        }
        if body.is_empty() || body.len() > MAX_BODY {
            abort_message("a body is 1 to 16384 bytes");
        }
        let ttl = if ttl == 0 { DEFAULT_TTL } else { ttl };
        if !(MIN_TTL..=MAX_TTL).contains(&ttl) {
            abort_message("a mail is kept a minute to 30 days");
        }
        if !distinct(&to) {
            abort_message("a recipient is named once");
        }
        let from = get_sender();

        let now = now();
        clear_expired(now, CLEAR_PER_SEND);

        let counter = CounterTable::new();
        let id = counter.get_index_pk().get(&()).map_or(0, |row| row.last) + 1;
        stored(counter.put(&Counter { last: id }));

        let size = body.len() as u32;
        let expires = now + ttl;
        let inboxes = InboxTable::new();
        for account in &to {
            stored(inboxes.put(&Inbox { to: *account, id }));
        }
        let head = MailHead { id, from, sent: now, expires, size, to };
        stored(MailTable::new().put(&head));
        let row = MailBody { id, body };
        stored(BodyTable::new().put(&row));

        let inline = if row.body.len() <= EVENT_INLINE_BODY { row.body } else { Vec::new() };
        let event = events::Mail { id, from: from.value, sent: now, expires, size, body: inline };
        emit(&Event::Mail(event), &head.to);
        id
    }

    /// The sender has these mails (1 to 64 ids) and needs them kept no
    /// longer. Each must be addressed to the sender and not acknowledged by
    /// it before; a mail is removed when its last recipient acknowledges.
    #[action]
    fn ack(ids: Vec<u64>) {
        if ids.is_empty() || ids.len() > MAX_ACK {
            abort_message("1 to 64 mails are acknowledged at a time");
        }
        let account = get_sender();
        let mails = MailTable::new();
        let inboxes = InboxTable::new();
        for id in &ids {
            let Some(mut head) = mails.get_index_pk().get(id) else { abort_message("no such mail") };
            let Some(at) = head.to.iter().position(|to| *to == account) else { abort_message("not addressed to you") };
            inboxes.erase(&(account, *id));
            if head.to.len() == 1 {
                BodyTable::new().erase(id);
                mails.remove(&head);
            } else {
                head.to.remove(at);
                stored(mails.put(&head));
            }
        }
        emit(&Event::Acked(events::Acked { account: account.value, ids }), &[]);
    }

    /// Removes up to `n` (1 to 32) mails whose time has run out, the one
    /// that expired first first. Anybody.
    #[action]
    fn sweep(n: u8) {
        if n == 0 || n > MAX_SWEEP {
            abort_message("1 to 32 mails are swept at a time");
        }
        clear_expired(now(), n as u32);
    }

    /// Sends `data` (1 to 1900 bytes, sealed by the sender's client) to the
    /// connected pages of `to` (1 to 64 accounts, each once). Nothing is
    /// stored: a reader that is away never learns of it.
    #[action]
    fn signal(to: Vec<AccountNumber>, data: Vec<u8>) {
        if to.is_empty() || to.len() > MAX_SIGNAL_READERS {
            abort_message("a signal has 1 to 64 readers");
        }
        if data.is_empty() || data.len() > MAX_SIGNAL {
            abort_message("a signal is 1 to 1900 bytes");
        }
        if !distinct(&to) {
            abort_message("a reader is named once");
        }
        let from = get_sender();
        emit(&Event::Signal(events::Signal { from: from.value, data }), &to);
    }
}

#[cfg(test)]
mod tests;
