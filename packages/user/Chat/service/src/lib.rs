//! Chat on chain.
//!
//! Messages are sealed by their sender's client and opened by their
//! readers' clients; the chain never sees a message. It keeps three things:
//!
//! - THE KEY DIRECTORY: each account's public chat keys (one to seal to, one
//!   to check signatures with). The transaction that sets them is signed by
//!   the account, and that is the chain's word that the keys are its own.
//!   Public.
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
//! THE REGISTRY OF ROOMS. A room is a public row: a name (unique text of 3
//! to 32 small letters, digits and hyphens, which is the row's key, so the
//! rooms lie in the order of their names), a title, a one-line description, a picture (a content id of a file kept in Files)
//! and an accent (a hue), its creator and admins, and counts of its
//! members and bans. Who joined and who is banned are rows of their own,
//! keyed by room and account, so that neither list rewrites the room. The
//! registry says who a room's people are; a room's messages are not here.
//! `public` is stored true and `keeper` is stored as given: neither has
//! any behaviour yet.
//!
//! THE NETWORK'S OWN ROOM (`wire::DEFAULT_ROOM`). One name is reserved and
//! its row is made by `init`, which the package's install runs as this
//! service's account: nobody can take the name first, and the row's creator
//! and first admin is the service's own account (`chat`). So what is done
//! to that room as its creator (its admins, and through them its bans and
//! its words) is done by whoever controls the account `chat`: the party
//! that can replace this service's code, which on a network booted from
//! the packages is the network's governance (`root` owns the accounts of
//! its services). It is the rule Branding has for the network's name and
//! logo, which only the account `branding` sets. Everybody is in that room
//! and no row says so: `joinRoom` and `leaveRoom` refuse it, its `members`
//! is 0, it has no place in the featured order and it cannot be closed. Its
//! admins need not be members (there are none); everything else is as for
//! any room.
//!
//! EXPIRY. Nothing runs by itself on a chain, so an expired mail is in the
//! tables until an action removes it. It is not readable in the meantime:
//! the queries refuse a row whose time has passed (`r-chat`).
//!
//! EVERY INPUT IS BOUNDED (`limits`), and each bound is checked before the
//! action does anything else. No action walks more rows than a stated
//! bound: `send` reads at most 33 key rows, removes at most 2 expired mails
//! (each at most 34 rows) and writes at most 35 rows; `ack` touches at most
//! 64 mails; `sweep` at most 32. A room's name is at most 32 bytes, held to
//! its form before anything is read by it. Of the room actions, `setAdmins` reads at
//! most 16 membership rows, and `closeRoom` and `sweepRoom` remove at most
//! 64 rows of a room; every other one touches a fixed handful.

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

    /// An account's public chat keys. Public.
    #[table(name = "KeysTable", index = 0)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Keys {
        #[primary_key]
        pub account: AccountNumber,
        /// 1 for the first keys, one more with every change.
        pub version: u32,
        /// The key others seal to: 33 bytes, a compressed P-256 point.
        pub enc_key: Vec<u8>,
        /// The key others check this account's signatures with: the same form.
        pub sign_key: Vec<u8>,
        /// The time of the block that set them, in seconds.
        pub set_at: u32,
    }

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

    // RETIRED, tables 5 to 9: the room tables as they were when a room's name
    // was an account number. Nothing reads or writes them. They are declared
    // only because the scratch chain on :8380 (which may not be reset while
    // the owner uses it) had that service installed, and the chain's
    // `packages` service refuses a schema that drops a table or changes a
    // row's type (Packages.cpp, setSchema). REMOVE these five and renumber
    // the room tables 5 to 8 at the next chain reset; no released chain
    // ever had them.
    #[table(name = "RetiredRoomTable", index = 5)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct RetiredRoom {
        pub name: AccountNumber,
        pub title: String,
        pub description: String,
        pub picture: Vec<u8>,
        pub accent: u16,
        pub creator: AccountNumber,
        pub admins: Vec<AccountNumber>,
        pub public: bool,
        pub created: u32,
        pub keeper: Option<AccountNumber>,
        pub members: u32,
        pub bans: u32,
    }
    impl RetiredRoom {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.name
        }
    }

    #[table(name = "RetiredMemberTable", index = 6)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct RetiredMember {
        pub room: AccountNumber,
        pub account: AccountNumber,
    }
    impl RetiredMember {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.room, self.account)
        }

        #[secondary_key(1)]
        fn by_account(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.room)
        }
    }

    #[table(name = "RetiredBanTable", index = 7)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct RetiredBan {
        pub room: AccountNumber,
        pub account: AccountNumber,
    }
    impl RetiredBan {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.room, self.account)
        }
    }

    #[table(name = "RetiredFeaturedTable", index = 8)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct RetiredFeatured {
        pub fewer: u32,
        pub older: u32,
        pub name: AccountNumber,
    }
    impl RetiredFeatured {
        #[primary_key]
        fn pk(&self) -> (u32, u32, AccountNumber) {
            (self.fewer, self.older, self.name)
        }
    }

    #[table(name = "RetiredRoomNameTable", index = 9)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct RetiredRoomName {
        #[primary_key]
        pub text: String,
        pub name: AccountNumber,
    }

    /// A room of the registry. Public.
    #[table(name = "RoomTable", index = 10)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Room {
        /// Unique: 3 to 32 of `a` to `z`, the digits and `-`, a letter
        /// first, no `-` last, no two together (`limits::a_room_name`).
        /// The key: the rooms lie in the order of their names' bytes, and
        /// the names that begin alike are one range.
        #[primary_key]
        pub name: String,
        /// 1 to 64 bytes, one line.
        pub title: String,
        /// At most 160 bytes, one line.
        pub description: String,
        /// The binary content id (36 bytes) of a file kept in Files; empty: none.
        pub picture: Vec<u8>,
        /// A hue, 0 to 359.
        pub accent: u16,
        pub creator: AccountNumber,
        /// 1 to 16 accounts, each a member, the creator among them. (Of
        /// the network's own room: 1 to 16 accounts, the creator among them.)
        pub admins: Vec<AccountNumber>,
        /// True. (A room that is not public is not built: nothing sets or reads this.)
        pub public: bool,
        /// The time of the block that made it, in seconds.
        pub created: u32,
        /// Who may hold the room's history. Stored; nothing reads it yet.
        pub keeper: Option<AccountNumber>,
        /// How many accounts have joined and not left: the rows of
        /// `MemberTable`. (0 for the network's own room.)
        pub members: u32,
        /// How many accounts are banned, at most 1,024: the rows of `BanTable`.
        pub bans: u32,
    }

    /// `account` joined `room`: a fact that is its key. Public.
    #[table(name = "MemberTable", index = 11)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Member {
        pub room: String,
        pub account: AccountNumber,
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

    /// `account` is banned from `room`: a fact that is its key. Public.
    #[table(name = "BanTable", index = 12)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Ban {
        pub room: String,
        pub account: AccountNumber,
    }
    impl Ban {
        #[primary_key]
        fn pk(&self) -> (String, AccountNumber) {
            (self.room.clone(), self.account)
        }
    }

    /// A room's place in the featured order, which is the order of this
    /// key: most members first, then newest, then by name. One row for
    /// each room but the network's own (which is in no order: a client
    /// shows it first by itself), replaced when the room's `members` changes.
    #[table(name = "FeaturedTable", index = 13)]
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
    use psibase::services::transact::Wrapper as Transact;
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

    fn a_key(key: &[u8]) -> bool {
        key.len() == KEY_LEN && (key[0] == 2 || key[0] == 3)
    }

    fn distinct(accounts: &[AccountNumber]) -> bool {
        accounts.iter().enumerate().all(|(at, account)| !accounts[..at].contains(account))
    }

    fn has_keys(keys: &KeysTable, account: AccountNumber) -> bool {
        keys.get_index_pk().get(&account).is_some()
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

    fn told_room(room: &Room) {
        let event = events::RoomChanged {
            name: room.name.clone(),
            present: true,
            title: room.title.clone(),
            description: room.description.clone(),
            picture: room.picture.clone(),
            accent: room.accent,
            creator: room.creator.value,
            admins: room.admins.iter().map(|admin| admin.value).collect(),
            public: room.public,
            created: room.created,
            keeper: room.keeper.map_or(0, |keeper| keeper.value),
            members: room.members,
            bans: room.bans,
        };
        emit(&Event::RoomChanged(event), &[]);
    }

    fn told_member(room: &Room, account: AccountNumber, joined: bool) {
        emit(&Event::RoomMember(events::RoomMember { name: room.name.clone(), account: account.value, joined, members: room.members }), &[]);
    }

    fn told_membership(room: &str, account: AccountNumber, joined: bool) {
        emit(&Event::RoomMembership(events::RoomMembership { name: room.to_string(), account: account.value, joined }), &[]);
    }

    fn told_ban(room: &Room, account: AccountNumber, banned: bool) {
        emit(&Event::RoomBan(events::RoomBan { name: room.name.clone(), account: account.value, banned, members: room.members, bans: room.bans }), &[]);
    }

    /// What a room says of itself, held to its bounds: before anything is read.
    fn check_words(title: &str, description: &str, picture: &[u8], accent: u16) {
        if title.is_empty() || title.len() > MAX_TITLE || !one_line(title) {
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

    fn check_keeper(keeper: Option<AccountNumber>) {
        if keeper.is_some_and(|keeper| !has_keys(&KeysTable::new(), keeper)) {
            abort_message("keeper has no chat key");
        }
    }

    /// The room of this name. (Text that can be no room's name is the name
    /// of no room: nothing is read for it.)
    fn room_of(rooms: &RoomTable, name: &String) -> Room {
        if !a_room_name(name) {
            abort_message(NO_ROOM);
        }
        let Some(room) = rooms.get_index_pk().get(name) else { abort_message(NO_ROOM) };
        room
    }

    fn admin_room(rooms: &RoomTable, name: &String) -> Room {
        let room = room_of(rooms, name);
        if !room.admins.contains(&get_sender()) {
            abort_message("admins only");
        }
        room
    }

    fn creators_room(rooms: &RoomTable, name: &String) -> Room {
        let room = room_of(rooms, name);
        if room.creator != get_sender() {
            abort_message("the creator only");
        }
        room
    }

    /// Stores a room whose `members` changed from `before`, and its new
    /// place in the featured order: one row removed and one written.
    /// (Never the network's own room: its `members` does not change.)
    fn put_counted(rooms: &RoomTable, room: &Room, before: u32) {
        let order = FeaturedTable::new();
        order.remove(&crate::featured(before, room.created, &room.name));
        stored(order.put(&crate::featured(room.members, room.created, &room.name)));
        stored(rooms.put(room));
    }

    fn member_row(members: &MemberTable, room: &str, account: AccountNumber) -> Option<Member> {
        members.get_index_pk().get(&(room.to_string(), account))
    }

    fn ban_row(bans: &BanTable, room: &str, account: AccountNumber) -> Option<Ban> {
        bans.get_index_pk().get(&(room.to_string(), account))
    }

    fn first_member(members: &MemberTable, room: &str) -> Option<Member> {
        members.get_index_pk().range((room.to_string(), AccountNumber::MIN)..=(room.to_string(), AccountNumber::MAX)).next()
    }

    fn first_ban(bans: &BanTable, room: &str) -> Option<Ban> {
        bans.get_index_pk().range((room.to_string(), AccountNumber::MIN)..=(room.to_string(), AccountNumber::MAX)).next()
    }

    /// Removes up to `most` of a room's membership rows, then ban rows.
    fn clear_room(room: &str, most: u32) {
        let members = MemberTable::new();
        let bans = BanTable::new();
        let mut cleared = 0;
        while cleared < most {
            if let Some(row) = first_member(&members, room) {
                members.remove(&row);
            } else if let Some(row) = first_ban(&bans, room) {
                bans.remove(&row);
            } else {
                break;
            }
            cleared += 1;
        }
    }

    /// Makes the network's own room (`wire::DEFAULT_ROOM`) if it is not
    /// there: the one room whose name nobody can take, with this service's
    /// account as its creator and only admin, no members (everybody is in
    /// it, and no row says so) and no place in the featured order. Its
    /// title is a word that is stored and not shown: a client shows the
    /// network's own name and logo there. This service's account only; the
    /// package's install runs it (`postinstall`). Done once: with the room
    /// there it does nothing, whoever its creator and admins are by then.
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
        let creator = get_service();
        let room = Room { name, title: "Everyone".to_string(), description: String::new(), picture: Vec::new(), accent: 0, creator, admins: vec![creator], public: true, created: now(), keeper: None, members: 0, bans: 0 };
        stored(rooms.put(&room));
        told_room(&room);
    }

    /// Makes the room `name`: a name no room has, 3 to 32 of `a` to `z`,
    /// the digits and `-`, a letter first, no `-` last and no two together
    /// (and not the one name that is the network's own room's). The
    /// sender must have chat keys; it pays for the rows and is the room's
    /// creator, its first admin and its first member. `title`: 1 to 64
    /// bytes; `description`: at most 160; both one line. `picture`: the
    /// binary content id (36 bytes) of a file kept in Files, or empty.
    /// `accent`: a hue, 0 to 359. `keeper`: an account with chat keys, or
    /// none (stored; nothing acts on it yet). The room is public.
    ///
    /// A name whose last room was closed cannot be used again until every
    /// membership and ban row of that room has been removed (`sweepRoom`):
    /// an old ban or member never attaches to a new room.
    #[action]
    fn createRoom(name: String, title: String, description: String, picture: Vec<u8>, accent: u16, keeper: Option<AccountNumber>) {
        if !a_room_name(&name) {
            abort_message("a room name is 3 to 32 of a-z, 0-9 and -, a letter first, no - last or doubled");
        }
        check_words(&title, &description, &picture, accent);
        if crate::the_default_room(&name) {
            abort_message("room name is reserved");
        }
        let creator = get_sender();
        if !has_keys(&KeysTable::new(), creator) {
            abort_message("sender has no chat key");
        }
        check_keeper(keeper);
        let rooms = RoomTable::new();
        if rooms.get_index_pk().get(&name).is_some() {
            abort_message("room name is taken");
        }
        let members = MemberTable::new();
        if first_member(&members, &name).is_some() || first_ban(&BanTable::new(), &name).is_some() {
            abort_message("room name is being cleared: sweepRoom first");
        }
        let room = Room { name, title, description, picture, accent, creator, admins: vec![creator], public: true, created: now(), keeper, members: 1, bans: 0 };
        stored(rooms.put(&room));
        stored(FeaturedTable::new().put(&crate::featured(1, room.created, &room.name)));
        stored(members.put(&Member { room: room.name.clone(), account: creator }));
        told_room(&room);
        told_member(&room, creator, true);
        told_membership(&room.name, creator, true);
    }

    /// Changes what the room says of itself: all of it, as in `createRoom`.
    /// An admin. (Of the network's own room the title and the picture are
    /// stored like any other and shown by no client: there a client shows
    /// the network's name and logo. Its description and accent are shown.)
    #[action]
    fn editRoom(name: String, title: String, description: String, picture: Vec<u8>, accent: u16, keeper: Option<AccountNumber>) {
        check_words(&title, &description, &picture, accent);
        let rooms = RoomTable::new();
        let mut room = admin_room(&rooms, &name);
        check_keeper(keeper);
        room.title = title;
        room.description = description;
        room.picture = picture;
        room.accent = accent;
        room.keeper = keeper;
        stored(rooms.put(&room));
        told_room(&room);
    }

    /// Sets the room's admins: 1 to 16 accounts, each once, each a member
    /// of the room, the creator among them (the creator stops being an
    /// admin only by handing the room over). An admin. (The network's own
    /// room has no member rows: any account can be made an admin of it.)
    #[action]
    fn setAdmins(name: String, admins: Vec<AccountNumber>) {
        if admins.is_empty() || admins.len() > MAX_ADMINS {
            abort_message("a room has 1 to 16 admins");
        }
        if !distinct(&admins) {
            abort_message("an admin is named once");
        }
        let rooms = RoomTable::new();
        let mut room = admin_room(&rooms, &name);
        if !admins.contains(&room.creator) {
            abort_message("the creator is an admin");
        }
        if !crate::the_default_room(&name) {
            let members = MemberTable::new();
            for admin in &admins {
                if member_row(&members, &name, *admin).is_none() {
                    abort_message("an admin is a member of the room");
                }
            }
        }
        room.admins = admins;
        stored(rooms.put(&room));
        told_room(&room);
    }

    /// Makes `to`, an admin of the room, its creator. The creator, who
    /// stays an admin.
    #[action]
    fn handOver(name: String, to: AccountNumber) {
        let rooms = RoomTable::new();
        let mut room = creators_room(&rooms, &name);
        if to == room.creator {
            abort_message("already the creator");
        }
        if !room.admins.contains(&to) {
            abort_message("the new creator must be an admin");
        }
        room.creator = to;
        stored(rooms.put(&room));
        told_room(&room);
    }

    /// Bans `account` from the room: it cannot join, and if it is a member
    /// it is one no longer. An admin (the creator is one) cannot be
    /// banned: take it from the admins first. At most 1,024 accounts are
    /// banned from a room. An admin.
    #[action]
    fn ban(name: String, account: AccountNumber) {
        let rooms = RoomTable::new();
        let mut room = admin_room(&rooms, &name);
        if room.admins.contains(&account) {
            abort_message("an admin cannot be banned");
        }
        let bans = BanTable::new();
        if ban_row(&bans, &name, account).is_some() {
            abort_message("already banned");
        }
        if room.bans >= MAX_BANS {
            abort_message("the ban list is full");
        }
        stored(bans.put(&Ban { room: name.clone(), account }));
        room.bans += 1;
        let members = MemberTable::new();
        let member = member_row(&members, &name, account);
        if let Some(row) = &member {
            members.remove(row);
            room.members -= 1;
            put_counted(&rooms, &room, room.members + 1);
        } else {
            stored(rooms.put(&room));
        }
        told_ban(&room, account, true);
        if member.is_some() {
            told_membership(&name, account, false);
        }
    }

    /// Lifts the ban of `account`, which may then join again. An admin.
    #[action]
    fn unban(name: String, account: AccountNumber) {
        let rooms = RoomTable::new();
        let mut room = admin_room(&rooms, &name);
        let bans = BanTable::new();
        let Some(row) = ban_row(&bans, &name, account) else { abort_message("not banned") };
        bans.remove(&row);
        room.bans -= 1;
        stored(rooms.put(&room));
        told_ban(&room, account, false);
    }

    /// The sender joins the room. It must have chat keys and not be banned.
    /// Nobody joins the network's own room: everybody is in it.
    #[action]
    fn joinRoom(name: String) {
        if crate::the_default_room(&name) {
            abort_message(EVERYONE);
        }
        let account = get_sender();
        if !has_keys(&KeysTable::new(), account) {
            abort_message("sender has no chat key");
        }
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        if ban_row(&BanTable::new(), &name, account).is_some() {
            abort_message("banned");
        }
        let members = MemberTable::new();
        if member_row(&members, &name, account).is_some() {
            abort_message("already a member");
        }
        let Some(count) = room.members.checked_add(1) else { abort_message("the room is full") };
        stored(members.put(&Member { room: name.clone(), account }));
        room.members = count;
        put_counted(&rooms, &room, count - 1);
        told_member(&room, account, true);
        told_membership(&name, account, true);
    }

    /// The sender leaves the room; if it was an admin it is one no longer.
    /// The creator cannot leave: it hands the room over or closes it.
    /// Nobody leaves the network's own room (not showing it is a setting
    /// of the client's).
    #[action]
    fn leaveRoom(name: String) {
        if crate::the_default_room(&name) {
            abort_message(EVERYONE);
        }
        let account = get_sender();
        let rooms = RoomTable::new();
        let mut room = room_of(&rooms, &name);
        let members = MemberTable::new();
        let Some(row) = member_row(&members, &name, account) else { abort_message("not a member") };
        if room.creator == account {
            abort_message("the creator cannot leave");
        }
        members.remove(&row);
        room.members -= 1;
        let admin = room.admins.iter().position(|admin| *admin == account);
        if let Some(at) = admin {
            room.admins.remove(at);
        }
        put_counted(&rooms, &room, room.members + 1);
        told_member(&room, account, false);
        if admin.is_some() {
            told_room(&room);
        }
        told_membership(&name, account, false);
    }

    /// Closes the room: its row is removed, and with it up to 64 of its
    /// membership and ban rows (members first). The creator. The network's
    /// own room is never closed, by anybody.
    ///
    /// What is left of a larger room is removed by `sweepRoom`, 64 rows at
    /// a time, by anybody. Until the last row is gone the name cannot be
    /// used for a new room, so that no old ban or member attaches to one.
    /// To every query the room and its lists are gone at once.
    #[action]
    fn closeRoom(name: String) {
        if crate::the_default_room(&name) {
            abort_message("the network's room is not closed");
        }
        let rooms = RoomTable::new();
        let room = creators_room(&rooms, &name);
        rooms.remove(&room);
        FeaturedTable::new().remove(&crate::featured(room.members, room.created, &name));
        clear_room(&name, CLOSE_SWEEP);
        emit(&Event::RoomChanged(events::RoomChanged { name, ..Default::default() }), &[]);
    }

    /// Removes up to `n` (1 to 64) membership and ban rows left by a room
    /// that was closed. Anybody; whoever removes them is credited the
    /// storage they free. Refused while a room of this name is open; with
    /// nothing left to remove it does nothing.
    #[action]
    fn sweepRoom(name: String, n: u8) {
        if n == 0 || n > MAX_ROOM_SWEEP {
            abort_message("1 to 64 rows are swept at a time");
        }
        if !a_room_name(&name) {
            abort_message(NO_ROOM);
        }
        if RoomTable::new().get_index_pk().get(&name).is_some() {
            abort_message("the room is open");
        }
        clear_room(&name, n as u32);
    }

    // THE RECORD. Four of these changes are what somebody may look for
    // later, and so would be history events too (stored by the node, read
    // through a query): a room made, closed, handed over, and a ban set
    // or lifted. None is declared: in this tree `#[event(history)]` needs
    // the service to link async-graphql (with `gql = false` the macro's
    // output does not compile), which an action service of one page must
    // not. Until then every change is a live event only, and the present
    // state is in the tables.

    // ------------------------------------------------------------- keys

    /// Sets the sender's chat keys. `expectVersion`: the version of the
    /// keys it has now, 0 for none; the new keys have the next. Each key is
    /// 33 bytes, a compressed P-256 point (first byte 2 or 3); whether it
    /// is on the curve is for whoever uses it to check.
    #[action]
    fn setKeys(expectVersion: u32, encKey: Vec<u8>, signKey: Vec<u8>) {
        if !a_key(&encKey) || !a_key(&signKey) {
            abort_message("a key is 33 bytes, the first 2 or 3");
        }
        let account = get_sender();
        let keys = KeysTable::new();
        let version = keys.get_index_pk().get(&account).map_or(0, |row| row.version);
        if version != expectVersion {
            abort_message("the keys are not at the version expected");
        }
        let Some(version) = version.checked_add(1) else { abort_message("no more versions") };
        let row = Keys { account, version, enc_key: encKey, sign_key: signKey, set_at: now() };
        stored(keys.put(&row));
        let event = events::KeysChanged { account: account.value, version, enc_key: row.enc_key, sign_key: row.sign_key };
        emit(&Event::KeysChanged(event), &[]);
    }

    /// Stores a sealed mail for `to` (1 to 32 accounts, each once, each
    /// with chat keys; the sender may be one of them), to be kept for `ttl`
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
        let keys = KeysTable::new();
        if !has_keys(&keys, from) {
            abort_message("sender has no chat key");
        }
        for account in &to {
            if !has_keys(&keys, *account) {
                abort_message("recipient has no chat key");
            }
        }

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
        if !has_keys(&KeysTable::new(), from) {
            abort_message("sender has no chat key");
        }
        emit(&Event::Signal(events::Signal { from: from.value, data }), &to);
    }
}

#[cfg(test)]
mod tests;
