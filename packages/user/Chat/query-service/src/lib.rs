//! Chat's queries.
//!
//! One GraphQL schema, served as pql and nothing else: a client compiles
//! its query text against the schema published at `/pql-schema` and posts
//! the compiled query to `/pql`; the answer is pssz (`psio::graphql`). No
//! query text is parsed here and no JSON is written: there is no `/graphql`.
//!
//! WHO MAY READ WHAT. The key directory is public, with whether an account
//! of a name exists (asked of Accounts), and so is the registry of rooms:
//! a room's row, its admins, members, bans, mutes, links, requests and
//! admin log, and what any account is to a room (`standing`). An inbox, a
//! mail and the list of an account's rooms (`myRooms`) are answered only
//! when the request's signed-in user is the user asked about, and the
//! refusal is the same words whatever the answer would have been.
//!
//! A CLOSED ROOM IS GONE AT ONCE. `closeRoom` marks the room; its rows
//! wait for `sweepRoom`, and no event tells of their going. So every
//! answer is defined over rooms that are open: a closed room is no room,
//! its lists are empty, nobody has a standing in it, and it is in nobody's
//! `myRooms`. A client applies the one event of the closing (`RoomChanged`
//! with `present` false) to all of them.
//!
//! A PRIVATE ROOM keeps no member list: `roomMembers` of it is empty and
//! its `members` is 0 (rows left from when it was public are not shown),
//! `standing` says `member` false for everybody, and it is in none of
//! `rooms`, `featuredRooms` and `searchRooms`, which list public rooms.
//! Its row (`room`), admins, bans, mutes, links, requests and log are on
//! chain and are answered like a public room's.
//!
//! BANS AND MUTES THAT HAVE ENDED are rows until somebody sweeps them:
//! `roomBans` and `roomMutes` give every row with its `until`, and
//! `standing` says who is bound at the block the answer was read at.
//!
//! EXPIRED ROWS ARE REFUSED. A mail whose time has run out stays in the
//! tables until an action removes it (`chat`: `send`, `sweep`), and no
//! event tells of its going. So that nothing can be read past its time,
//! and so that an answer does not depend on when somebody happened to
//! sweep, an inbox answer is defined as: the rows addressed to the user,
//! not acknowledged by it, WITH `expires` GREATER THAN THE TIME OF THE
//! BLOCK THE ANSWER WAS READ AT (`time`, beside `headBlock`). This is the
//! one place a field depends on the block of the query, by the owner's
//! decision. A client keeps its copy in step without asking again: it
//! applies `Mail` and `Acked` events, and drops a row by itself when the
//! chain's time reaches the row's `expires`.
//!
//! A ROOM'S NAME IS TEXT (`String`), in every argument and every answer.
//! THE NETWORK'S OWN ROOM (`chat_wire::DEFAULT_ROOM`) is a room like any
//! other to `room`, `rooms`, `searchRooms`, `standing` and the lists. It
//! has no members on chain, so `roomMembers` of it is empty and its
//! `members` is 0; and it is not in `featuredRooms`, which is the order of
//! the other public rooms (a client shows it first itself, under the
//! network's name and logo: its `title` and `picture` are empty).
//!
//! Every query is a key lookup or one bounded page of a range.

#[psibase::service(name = "chat+1")]
#[allow(non_snake_case)]
mod service {
    use chat::tables::{AdminTable, BanTable, BodyTable, FeaturedTable, InboxTable, KeysTable, LinkTable, LogTable, MailHead, MailTable, MemberTable, MuteTable, RequestTable, RoomTable};
    use chat_wire::limits::{a_room_name, name_byte, LINK_ID_LEN, MAX_RECIPIENTS, ROOM_NAME_MAX};
    use chat_wire::rights;
    use std::ops::Bound;
    use psibase::services::{accounts, http_server};
    use psibase::*;
    use psio::graphql::{Connection, Edge, PageInfo};

    const CHAT: AccountNumber = chat::SERVICE;

    /// The most mails one page of an inbox has.
    pub const MAX_ROWS: usize = 50;
    /// The mails of a page when `first` is not given.
    pub const DEFAULT_ROWS: usize = 25;
    /// The most bytes of bodies one page carries (a body is up to 16 KiB):
    /// a page ends before the mail that would pass it, and always has at
    /// least one mail.
    pub const MAX_PAGE_BYTES: usize = 256 * 1024;
    /// The most inbox rows one page looks at. Rows that are expired and not
    /// yet removed are looked at and left out; this bounds the walk over them.
    pub const MAX_SCAN: usize = 200;

    const NOT_A_CURSOR: &str = "not a cursor of this list";

    /// What a field that can refuse answers: the refusal is the field's
    /// error, in these words, and the field is null.
    type Answer<T> = Result<T, String>;

    /// An account's public chat keys. A key is 33 bytes, as hex.
    #[derive(psio::GraphqlObject)]
    pub struct Keys {
        pub account: AccountNumber,
        pub version: u32,
        pub enc_key: String,
        pub sign_key: String,
        pub set_at: u32,
    }

    /// What is known of an account name: whether the network has an
    /// account of that name (Accounts says), and its chat keys if it has
    /// set any. An account that exists and has no keys has not opened Chat.
    #[derive(psio::GraphqlObject)]
    pub struct Account {
        pub account: AccountNumber,
        pub exists: bool,
        pub keys: Option<Keys>,
    }

    /// A mail in a reader's inbox. `body`: the sealed bytes, as hex.
    #[derive(psio::GraphqlObject)]
    pub struct Mail {
        pub id: u64,
        pub from: AccountNumber,
        pub sent: u32,
        pub expires: u32,
        pub size: u32,
        pub body: String,
    }

    /// A room of the registry, as `chat` keeps it. `name`: its name, text
    /// of 3 to 32 small letters, digits and hyphens. `picture`: the binary
    /// content id (36 bytes) of a file kept in Files, as hex; empty for
    /// none. `accent`: a hue, 0 to 359. `keepKind`/`keepN` and
    /// `newcomerKind`/`newcomerN`: the history limits (`chat_wire::history`).
    /// `defaults`: what members may do (`chat_wire::permissions`).
    /// `members`: 0 for a private room. The admin log holds the entries
    /// `logFirst` up to (not with) `logNext`.
    #[derive(psio::GraphqlObject)]
    pub struct Room {
        pub name: String,
        pub title: String,
        pub description: String,
        pub picture: String,
        pub accent: u32,
        pub owner: AccountNumber,
        pub private: bool,
        pub announce: bool,
        pub slow: u32,
        pub timer: u32,
        pub keep_kind: u32,
        pub keep_n: u32,
        pub newcomer_kind: u32,
        pub newcomer_n: u32,
        pub requests: bool,
        pub defaults: u32,
        pub epoch: u32,
        pub created: u32,
        pub members: u32,
        pub admins: u32,
        pub bans: u32,
        pub log_first: u64,
        pub log_next: u64,
        pub keeper: Option<AccountNumber>,
    }

    /// An admin of a room: its rights (`chat_wire::rights`), its title,
    /// who named it and when.
    #[derive(psio::GraphqlObject)]
    pub struct RoomAdmin {
        pub room: String,
        pub account: AccountNumber,
        pub rights: u32,
        pub title: String,
        pub by: AccountNumber,
        pub at: u32,
    }

    /// A member of a public room, and when it joined.
    #[derive(psio::GraphqlObject)]
    pub struct RoomMember {
        pub room: String,
        pub account: AccountNumber,
        pub at: u32,
    }

    /// A ban: `until` none is a ban with no end; one at or before `time`
    /// has ended and binds nobody.
    #[derive(psio::GraphqlObject)]
    pub struct RoomBan {
        pub room: String,
        pub account: AccountNumber,
        pub by: AccountNumber,
        pub reason: String,
        pub until: Option<u32>,
        pub at: u32,
    }

    #[derive(psio::GraphqlObject)]
    pub struct RoomMute {
        pub room: String,
        pub account: AccountNumber,
        pub by: AccountNumber,
        pub until: u32,
        pub at: u32,
    }

    /// An invite link. `id`: its public key (33 bytes), as hex.
    #[derive(psio::GraphqlObject)]
    pub struct RoomLink {
        pub room: String,
        pub id: String,
        pub by: AccountNumber,
        pub label: String,
        pub expires: Option<u32>,
        pub limit: Option<u32>,
        pub used: u32,
        pub revoked: bool,
        pub at: u32,
    }

    /// A request to join that waits. `link`: the id of the link it came
    /// by, as hex; empty if it came by none.
    #[derive(psio::GraphqlObject)]
    pub struct RoomRequest {
        pub room: String,
        pub account: AccountNumber,
        pub link: String,
        pub at: u32,
    }

    /// An entry of a room's admin log. `kind`: `chat_wire::log::Kind`.
    #[derive(psio::GraphqlObject)]
    pub struct LogEntry {
        pub room: String,
        pub seq: u64,
        pub at: u32,
        pub actor: AccountNumber,
        pub kind: u32,
        pub subject: Option<AccountNumber>,
        pub detail: String,
    }

    /// What an account is to a room, at the block the answer was read at:
    /// the one question a client or a relaying node asks before it
    /// believes a line. `rights`: all of them for the owner, the admin
    /// row's for an admin, 0 otherwise. `member`: of a public room (always
    /// false of a private one, which keeps no list, and of the network's
    /// own, which everybody is in). `banned`: a ban binds it now, until
    /// `bannedUntil` (none: with no end), for `banReason`. `mutedUntil`:
    /// the end of a mute that binds it now. `requested`: a request waits.
    #[derive(psio::GraphqlObject)]
    pub struct Standing {
        pub owner: bool,
        pub rights: u32,
        pub title: String,
        pub member: bool,
        pub banned: bool,
        pub banned_until: Option<u32>,
        pub ban_reason: String,
        pub muted_until: Option<u32>,
        pub requested: bool,
    }

    /// One of an account's rooms, with what the account is to it.
    #[derive(psio::GraphqlObject)]
    pub struct MyRoom {
        pub room: Room,
        pub standing: Standing,
    }

    fn room_of(row: chat::tables::Room) -> Room {
        Room {
            name: row.name,
            title: row.title,
            description: row.description,
            picture: psio::hex::to_hex_lower(&row.picture),
            accent: row.accent as u32,
            owner: row.owner,
            private: row.private,
            announce: row.announce,
            slow: row.slow,
            timer: row.timer,
            keep_kind: row.keep_kind as u32,
            keep_n: row.keep_n,
            newcomer_kind: row.newcomer_kind as u32,
            newcomer_n: row.newcomer_n,
            requests: row.requests,
            defaults: row.defaults,
            epoch: row.epoch,
            created: row.created,
            members: if row.private { 0 } else { row.members },
            admins: row.admins as u32,
            bans: row.bans,
            log_first: row.log_first,
            log_next: row.log_next,
            keeper: row.keeper,
        }
    }

    /// The open room of this name, as its row; text that can be no room's
    /// name is no room's, and a closed room is no room.
    fn room_row(name: &String) -> Option<chat::tables::Room> {
        if !a_room_name(name) {
            return None;
        }
        RoomTable::with_service(CHAT).get_index_pk().get(name).filter(|row| !row.closed)
    }

    fn room(name: &String) -> Option<Room> {
        room_row(name).map(room_of)
    }

    fn standing_in(room: &chat::tables::Room, account: AccountNumber, now: u32) -> Standing {
        let key = (room.name.clone(), account);
        let owner = room.owner == account;
        let admin = AdminTable::with_service(CHAT).get_index_pk().get(&key);
        let ban = BanTable::with_service(CHAT).get_index_pk().get(&key).filter(|ban| chat::binds(ban.until, now));
        let mute = MuteTable::with_service(CHAT).get_index_pk().get(&key).filter(|mute| mute.until > now);
        Standing {
            owner,
            rights: if owner { rights::ALL } else { admin.as_ref().map_or(0, |row| row.rights) },
            title: admin.map_or(String::new(), |row| row.title),
            member: !room.private && MemberTable::with_service(CHAT).get_index_pk().get(&key).is_some(),
            banned: ban.is_some(),
            banned_until: ban.as_ref().and_then(|ban| ban.until),
            ban_reason: ban.map_or(String::new(), |ban| ban.reason),
            muted_until: mute.map(|mute| mute.until),
            requested: RequestTable::with_service(CHAT).get_index_pk().get(&key).is_some(),
        }
    }

    /// The rows of one page: `first`, held to the most a page has.
    fn page_size(first: Option<i32>) -> usize {
        first.map_or(DEFAULT_ROWS, |first| (first.max(0) as usize).min(MAX_ROWS))
    }

    /// One page of a list whose rows are all returned: up to `limit` of
    /// `rows` (which begin after the cursor), each with its cursor.
    fn page<T>(limit: usize, after: bool, mut rows: impl Iterator<Item = (String, T)>) -> Connection<T> {
        let mut edges: Vec<Edge<T>> = Vec::new();
        let mut more = false;
        while let Some((cursor, node)) = rows.next() {
            if edges.len() == limit {
                more = true;
                break;
            }
            edges.push(Edge { cursor, node });
        }
        let page_info = PageInfo {
            has_previous_page: after,
            has_next_page: more,
            start_cursor: edges.first().map(|edge| edge.cursor.clone()),
            end_cursor: edges.last().map(|edge| edge.cursor.clone()),
        };
        Connection { edges, page_info }
    }

    /// Whether `text` can begin a room's name: at most 32 of the bytes a
    /// name is written with.
    fn name_text(text: &str) -> bool {
        text.len() <= ROOM_NAME_MAX && text.bytes().all(name_byte)
    }

    /// A cursor that is a room's name, or a place between names: text a
    /// name can begin with, not empty.
    fn name_cursor(after: &Option<String>) -> Answer<()> {
        if after.as_deref().is_some_and(|cursor| cursor.is_empty() || !name_text(cursor)) {
            return Err(NOT_A_CURSOR.to_string());
        }
        Ok(())
    }

    /// One page of a list some of whose rows are left out: up to `limit`
    /// of the rows that are given (`Some`), having looked at no more than
    /// `MAX_SCAN` rows. `endCursor` is the last row looked at, given or
    /// not, so a page can be short or empty and still have a next page.
    fn scanned<T>(limit: usize, after: bool, rows: impl Iterator<Item = (String, Option<T>)>) -> Connection<T> {
        let mut edges: Vec<Edge<T>> = Vec::new();
        let mut more = false;
        let mut last_seen = None;
        for (scanned, (cursor, node)) in rows.enumerate() {
            if edges.len() == limit || scanned == MAX_SCAN {
                more = true;
                break;
            }
            if let Some(node) = node {
                edges.push(Edge { cursor: cursor.clone(), node });
            }
            last_seen = Some(cursor);
        }
        let page_info = PageInfo { has_previous_page: after, has_next_page: more, start_cursor: edges.first().map(|edge| edge.cursor.clone()), end_cursor: last_seen };
        Connection { edges, page_info }
    }

    /// One page of the PUBLIC rooms whose names begin with `prefix`, in
    /// the order of their names: one range of the rooms' own key, private
    /// and closed rooms left out. A cursor is a room's name.
    fn rooms_from(prefix: &str, first: Option<i32>, after: Option<String>) -> Answer<Connection<Room>> {
        name_cursor(&after)?;
        // A cursor before the prefix's range begins nothing sooner than the range.
        let start = match &after {
            Some(cursor) if cursor.as_str() >= prefix => Bound::Excluded(cursor.clone()),
            _ => Bound::Included(prefix.to_string()),
        };
        let rooms = RoomTable::with_service(CHAT);
        let index = rooms.get_index_pk();
        let rows = index.range((start, Bound::Unbounded)).take_while(|row| row.name.starts_with(prefix)).map(|row| (row.name.clone(), (!row.private && !row.closed).then(|| room_of(row))));
        Ok(scanned(page_size(first), after.is_some(), rows))
    }

    /// A cursor of a list of accounts: the account's number, as 16 hex digits.
    fn account_cursor(account: AccountNumber) -> String {
        cursor(account.value)
    }

    /// Where a list of accounts continues after `after`: none if nothing
    /// can follow it.
    fn accounts_after(after: &Option<String>) -> Answer<Option<AccountNumber>> {
        Ok(match after {
            None => Some(AccountNumber::MIN),
            Some(cursor) => id_of(cursor).ok_or(NOT_A_CURSOR)?.checked_add(1).map(AccountNumber::new),
        })
    }

    /// A cursor of the featured order: a room's key in it, as 16 hex
    /// digits (what is left of the most members, then of the latest time)
    /// and then the room's name.
    fn featured_cursor(key: &chat::tables::Featured) -> String {
        let mut bytes = [0u8; 8];
        bytes[..4].copy_from_slice(&key.fewer.to_be_bytes());
        bytes[4..].copy_from_slice(&key.older.to_be_bytes());
        let mut cursor = psio::hex::to_hex_lower(&bytes);
        cursor.push_str(&key.name);
        cursor
    }

    fn featured_of(cursor: &str) -> Option<(u32, u32, String)> {
        let (place, name) = (cursor.get(..16)?, cursor.get(16..)?);
        if name.is_empty() || !name_text(name) {
            return None;
        }
        let bytes = psio::hex::from_hex(place).ok()?;
        let fewer = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?);
        let older = u32::from_be_bytes(bytes.get(4..8)?.try_into().ok()?);
        Some((fewer, older, name.to_string()))
    }

    /// A cursor of an inbox: a mail's id, as 16 hex digits.
    fn cursor(id: u64) -> String {
        psio::hex::to_hex_lower(&id.to_be_bytes())
    }

    fn id_of(cursor: &str) -> Option<u64> {
        if cursor.len() != 16 {
            return None;
        }
        Some(u64::from_be_bytes(psio::hex::from_hex(cursor).ok()?.try_into().ok()?))
    }

    fn status() -> Option<StatusRow> {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key()).ok().flatten()
    }

    struct Query {
        user: Option<AccountNumber>,
        /// The time of the block this request is answered at, in seconds:
        /// what an action run in the same state would be given as the time.
        now: u32,
        head_block: u32,
    }

    impl Query {
        fn check_user(&self, user: AccountNumber) -> Answer<()> {
            if self.user != Some(user) {
                return Err(format!("permission denied: this is answered to '{user}' only, signed in to chat"));
            }
            Ok(())
        }

        fn keys_of(&self, table: &KeysTable, account: AccountNumber) -> Option<Keys> {
            table.get_index_pk().get(&account).map(|row| Keys {
                account: row.account,
                version: row.version,
                enc_key: psio::hex::to_hex_lower(&row.enc_key),
                sign_key: psio::hex::to_hex_lower(&row.sign_key),
                set_at: row.set_at,
            })
        }

        fn account_of(&self, table: &KeysTable, account: AccountNumber) -> Account {
            let keys = self.keys_of(table, account);
            // (A key row is set by a transaction the account signed: it exists.)
            let exists = keys.is_some() || (account.value != 0 && accounts::Wrapper::call().exists(account));
            Account { account, exists, keys }
        }

        /// The mail of a head, if its time has not run out.
        fn mail_of(&self, head: MailHead) -> Option<Mail> {
            if chat::expired(head.expires, self.now) {
                return None;
            }
            let body = BodyTable::with_service(CHAT).get_index_pk().get(&head.id)?;
            Some(Mail { id: head.id, from: head.from, sent: head.sent, expires: head.expires, size: head.size, body: psio::hex::to_hex_lower(&body.body) })
        }
    }

    // The query root, on psio's engine alone: each method is a field, its
    // parameters the field's arguments, an `Err` the field's error.
    #[psio::graphql_object]
    impl Query {
        /// The head block's number, as of this request (as `tokens` gives
        /// it): a page applies the events of later blocks only.
        fn headBlock(&self) -> u32 {
            self.head_block
        }

        /// The block time this request was answered at, in seconds. A mail
        /// with `expires` at or before it is not returned by any field.
        fn time(&self) -> u32 {
            self.now
        }

        /// An account's public chat keys; none if it has set none.
        fn keys(&self, account: AccountNumber) -> Option<Keys> {
            self.keys_of(&KeysTable::with_service(CHAT), account)
        }

        /// The keys of up to 32 accounts, in the order asked; none for an
        /// account that has set none.
        fn keysOf(&self, accounts: Vec<AccountNumber>) -> Answer<Vec<Option<Keys>>> {
            if accounts.len() > MAX_RECIPIENTS {
                return Err("at most 32 accounts".to_string());
            }
            let table = KeysTable::with_service(CHAT);
            Ok(accounts.iter().map(|account| self.keys_of(&table, *account)).collect())
        }

        /// Whether the network has an account of this name, and its chat
        /// keys. Public, as the key directory and the accounts are.
        fn account(&self, name: AccountNumber) -> Account {
            self.account_of(&KeysTable::with_service(CHAT), name)
        }

        /// The same of up to 32 names, in the order asked.
        fn accountsOf(&self, accounts: Vec<AccountNumber>) -> Answer<Vec<Account>> {
            if accounts.len() > MAX_RECIPIENTS {
                return Err("at most 32 accounts".to_string());
            }
            let table = KeysTable::with_service(CHAT);
            Ok(accounts.iter().map(|account| self.account_of(&table, *account)).collect())
        }

        /// `user`'s mail that it has not acknowledged and whose time has
        /// not run out (see the top of this file), oldest first (by id).
        /// The user only.
        ///
        /// A page has at most `first` mails (50 at most, 25 if not given)
        /// and at most 256 KiB of bodies. `pageInfo.endCursor` is where the
        /// next page continues (`after`): the last inbox row this page
        /// looked at, which may be an expired row that was left out, so a
        /// page can be short or even empty and still have a next page.
        /// Follow `hasNextPage`, not the number of rows.
        fn inbox(&self, user: AccountNumber, first: Option<i32>, after: Option<String>) -> Answer<Connection<Mail>> {
            self.check_user(user)?;
            let limit = first.map_or(DEFAULT_ROWS, |first| (first.max(0) as usize).min(MAX_ROWS));
            let start = match &after {
                None => Some(0),
                Some(cursor) => id_of(cursor).ok_or(NOT_A_CURSOR)?.checked_add(1),
            };
            let mut edges: Vec<Edge<Mail>> = Vec::new();
            let mut more = false;
            let mut last_seen = None;
            if let Some(start) = start {
                let mails = MailTable::with_service(CHAT);
                let inboxes = InboxTable::with_service(CHAT);
                let index = inboxes.get_index_pk();
                let mut bytes = 0;
                for (scanned, row) in index.range((user, start)..=(user, u64::MAX)).enumerate() {
                    if edges.len() == limit || scanned == MAX_SCAN {
                        more = true;
                        break;
                    }
                    if let Some(head) = mails.get_index_pk().get(&row.id) {
                        let size = head.size as usize;
                        if !chat::expired(head.expires, self.now) && !edges.is_empty() && bytes + size > MAX_PAGE_BYTES {
                            more = true;
                            break;
                        }
                        if let Some(mail) = self.mail_of(head) {
                            bytes += size;
                            edges.push(Edge { cursor: cursor(row.id), node: mail });
                        }
                    }
                    last_seen = Some(row.id);
                }
            }
            let page_info = PageInfo {
                has_previous_page: after.is_some(),
                has_next_page: more,
                start_cursor: edges.first().map(|edge| edge.cursor.clone()),
                end_cursor: last_seen.map(cursor),
            };
            Ok(Connection { edges, page_info })
        }

        /// One mail of `user`'s inbox; none if there is none with this id
        /// addressed to it, if the user acknowledged it, or if its time has
        /// run out. The user only.
        fn mail(&self, user: AccountNumber, id: u64) -> Answer<Option<Mail>> {
            self.check_user(user)?;
            if InboxTable::with_service(CHAT).get_index_pk().get(&(user, id)).is_none() {
                return Ok(None);
            }
            Ok(MailTable::with_service(CHAT).get_index_pk().get(&id).and_then(|head| self.mail_of(head)))
        }

        /// The room of this name, public or private; none if there is
        /// none (or it was closed).
        fn room(&self, name: String) -> Option<Room> {
            room(&name)
        }

        /// The PUBLIC rooms, the network's own among them, in the order of
        /// their names (of the names' bytes: a name comes before every
        /// name it begins). A page has at most `first` rooms (50 at most,
        /// 25 if not given); a cursor is a room's name. Private rooms are
        /// looked at and left out, so a page can be short and still have a
        /// next page: follow `hasNextPage`, and continue at `endCursor`.
        fn rooms(&self, first: Option<i32>, after: Option<String>) -> Answer<Connection<Room>> {
            rooms_from("", first, after)
        }

        /// The public rooms in the featured order, without the network's
        /// own (which a client shows first by itself): the room with the
        /// most members first; of rooms with as many, the newest
        /// (`created`) first; of those made at the same time, the one
        /// whose name comes first. A cursor is a place in the order (16
        /// hex digits, then a name), not a room, and a room whose count
        /// changes between two pages can be met twice or missed.
        fn featuredRooms(&self, first: Option<i32>, after: Option<String>) -> Answer<Connection<Room>> {
            let start = match &after {
                None => Bound::Unbounded,
                Some(cursor) => Bound::Excluded(featured_of(cursor).ok_or(NOT_A_CURSOR)?),
            };
            let order = FeaturedTable::with_service(CHAT);
            let index = order.get_index_pk();
            let rows = index.range((start, Bound::Unbounded)).filter_map(|row| Some((featured_cursor(&row), room(&row.name)?)));
            Ok(page(page_size(first), after.is_some(), rows))
        }

        /// The PUBLIC rooms whose NAME begins with `prefix` (at most 32 of
        /// `a` to `z`, the digits and `-`; empty: every room), in the
        /// order of their names. Titles and descriptions are not searched.
        /// Paged as `rooms`.
        fn searchRooms(&self, prefix: String, first: Option<i32>, after: Option<String>) -> Answer<Connection<Room>> {
            if !name_text(&prefix) {
                return Err("a prefix is at most 32 characters of a room name".to_string());
            }
            rooms_from(&prefix, first, after)
        }

        /// The room's admins (the owner is not one of them: `room.owner`),
        /// in the order of their numbers; empty for a room that does not
        /// exist. A page has at most `first` rows (50 at most, 25 if not
        /// given); a cursor is an account's number as 16 hex digits.
        fn roomAdmins(&self, name: String, first: Option<i32>, after: Option<String>) -> Answer<Connection<RoomAdmin>> {
            let Some((start, limit)) = accounts_page(&name, first, &after)? else { return Ok(empty(first, &after)) };
            let table = AdminTable::with_service(CHAT);
            let index = table.get_index_pk();
            let rows = index.range(start).map(|row| (account_cursor(row.account), RoomAdmin { room: row.room, account: row.account, rights: row.rights, title: row.title, by: row.by, at: row.at }));
            Ok(page(limit, after.is_some(), rows))
        }

        /// The accounts that joined the public room: as `roomAdmins`.
        /// Empty for a private room (its list is not on chain) and for the
        /// network's own (who is in it is who is connected).
        fn roomMembers(&self, name: String, first: Option<i32>, after: Option<String>) -> Answer<Connection<RoomMember>> {
            let Some((start, limit)) = accounts_page(&name, first, &after)? else { return Ok(empty(first, &after)) };
            if room_row(&name).is_some_and(|room| room.private) {
                return Ok(empty(first, &after));
            }
            let table = MemberTable::with_service(CHAT);
            let index = table.get_index_pk();
            let rows = index.range(start).map(|row| (account_cursor(row.account), RoomMember { room: row.room, account: row.account, at: row.at }));
            Ok(page(limit, after.is_some(), rows))
        }

        /// The room's bans, those that have ended and are not yet swept
        /// among them (`until` says): as `roomAdmins`.
        fn roomBans(&self, name: String, first: Option<i32>, after: Option<String>) -> Answer<Connection<RoomBan>> {
            let Some((start, limit)) = accounts_page(&name, first, &after)? else { return Ok(empty(first, &after)) };
            let table = BanTable::with_service(CHAT);
            let index = table.get_index_pk();
            let rows = index.range(start).map(|row| (account_cursor(row.account), RoomBan { room: row.room, account: row.account, by: row.by, reason: row.reason, until: row.until, at: row.at }));
            Ok(page(limit, after.is_some(), rows))
        }

        /// The room's mutes: as `roomBans`.
        fn roomMutes(&self, name: String, first: Option<i32>, after: Option<String>) -> Answer<Connection<RoomMute>> {
            let Some((start, limit)) = accounts_page(&name, first, &after)? else { return Ok(empty(first, &after)) };
            let table = MuteTable::with_service(CHAT);
            let index = table.get_index_pk();
            let rows = index.range(start).map(|row| (account_cursor(row.account), RoomMute { room: row.room, account: row.account, by: row.by, until: row.until, at: row.at }));
            Ok(page(limit, after.is_some(), rows))
        }

        /// The requests to join the room that wait: as `roomAdmins`.
        fn roomRequests(&self, name: String, first: Option<i32>, after: Option<String>) -> Answer<Connection<RoomRequest>> {
            let Some((start, limit)) = accounts_page(&name, first, &after)? else { return Ok(empty(first, &after)) };
            let table = RequestTable::with_service(CHAT);
            let index = table.get_index_pk();
            let rows = index.range(start).map(|row| (account_cursor(row.account), RoomRequest { room: row.room, account: row.account, link: psio::hex::to_hex_lower(&row.link), at: row.at }));
            Ok(page(limit, after.is_some(), rows))
        }

        /// The room's invite links, the revoked, expired and used up among
        /// them until they are swept, in the order of their ids. Paged as
        /// `roomAdmins`; a cursor is a link's id, as hex.
        fn roomLinks(&self, name: String, first: Option<i32>, after: Option<String>) -> Answer<Connection<RoomLink>> {
            let start = match &after {
                None => Bound::Included((name.clone(), Vec::new())),
                Some(cursor) => Bound::Excluded((name.clone(), psio::hex::from_hex(cursor).ok().filter(|id| id.len() == LINK_ID_LEN).ok_or(NOT_A_CURSOR)?)),
            };
            if room_row(&name).is_none() {
                return Ok(empty(first, &after));
            }
            let table = LinkTable::with_service(CHAT);
            let index = table.get_index_pk();
            let rows = index.range((start, Bound::Unbounded)).take_while(|row| row.room == name).map(|row| {
                let id = psio::hex::to_hex_lower(&row.id);
                (id.clone(), RoomLink { room: row.room, id, by: row.by, label: row.label, expires: row.expires, limit: row.limit, used: row.used, revoked: row.revoked, at: row.at })
            });
            Ok(page(page_size(first), after.is_some(), rows))
        }

        /// The room's admin log, NEWEST FIRST: the entries before `before`
        /// (a `seq`; not given: from the newest), at most `first` (50 at
        /// most, 25 if not given). The next page is asked with `before`
        /// the last `seq` of this one; `hasNextPage` says whether the room
        /// keeps older entries (it keeps the last 1,024). A cursor is a
        /// `seq` as 16 hex digits.
        fn roomLog(&self, name: String, before: Option<u64>, first: Option<i32>) -> Connection<LogEntry> {
            let limit = page_size(first);
            let mut edges: Vec<Edge<LogEntry>> = Vec::new();
            let mut more = false;
            if let Some(room) = room_row(&name) {
                let end = before.map_or(room.log_next, |before| before.min(room.log_next));
                let table = LogTable::with_service(CHAT);
                let index = table.get_index_pk();
                let mut seq = end;
                while seq > room.log_first && edges.len() < limit {
                    seq -= 1;
                    if let Some(row) = index.get(&(name.clone(), seq)) {
                        edges.push(Edge { cursor: cursor(seq), node: LogEntry { room: row.room, seq: row.seq, at: row.at, actor: row.actor, kind: row.kind as u32, subject: row.subject, detail: row.detail } });
                    }
                }
                more = seq > room.log_first;
            }
            let page_info = PageInfo { has_previous_page: before.is_some(), has_next_page: more, start_cursor: edges.first().map(|edge| edge.cursor.clone()), end_cursor: edges.last().map(|edge| edge.cursor.clone()) };
            Connection { edges, page_info }
        }

        /// What `account` is to the room; none for a room that does not
        /// exist. Public.
        fn standing(&self, name: String, account: AccountNumber) -> Option<Standing> {
            room_row(&name).map(|room| standing_in(&room, account, self.now))
        }

        /// `user`'s rooms: those it owns, is an admin of, is a member of
        /// or asks to join, each once, in the order of their names, each
        /// with what the user is to it. The user only.
        ///
        /// Paged as `inbox`: `pageInfo.endCursor` is the last room this
        /// page looked at (a room's name), which may be a closed room that
        /// is left out, so a page can be short and still have a next page.
        /// Follow `hasNextPage`.
        fn myRooms(&self, user: AccountNumber, first: Option<i32>, after: Option<String>) -> Answer<Connection<MyRoom>> {
            self.check_user(user)?;
            name_cursor(&after)?;
            let limit = page_size(first);
            let start = || match &after {
                Some(cursor) => Bound::Excluded((user, cursor.clone())),
                None => Bound::Included((user, String::new())),
            };
            // The next names of each of the four lists, merged: each list
            // is in the order of names, so the first `limit + 1` of the
            // merge are among the first `limit + 1` of each.
            let mut names: Vec<String> = Vec::new();
            {
                let table = RoomTable::with_service(CHAT);
                names.extend(table.get_index::<(AccountNumber, String)>(1).range((start(), Bound::Unbounded)).take_while(|row| row.owner == user).take(limit + 1).map(|row| row.name));
            }
            {
                let table = AdminTable::with_service(CHAT);
                names.extend(table.get_index::<(AccountNumber, String)>(1).range((start(), Bound::Unbounded)).take_while(|row| row.account == user).take(limit + 1).map(|row| row.room));
            }
            {
                let table = MemberTable::with_service(CHAT);
                names.extend(table.get_index::<(AccountNumber, String)>(1).range((start(), Bound::Unbounded)).take_while(|row| row.account == user).take(limit + 1).map(|row| row.room));
            }
            {
                let table = RequestTable::with_service(CHAT);
                names.extend(table.get_index::<(AccountNumber, String)>(1).range((start(), Bound::Unbounded)).take_while(|row| row.account == user).take(limit + 1).map(|row| row.room));
            }
            names.sort();
            names.dedup();
            let now = self.now;
            let rows = names.into_iter().map(|name| {
                // (A member row left in a room that went private is no membership.)
                let node = room_row(&name).map(|row| (standing_in(&row, user, now), row)).filter(|(standing, _)| standing.owner || standing.rights != 0 || standing.member || standing.requested);
                (name, node.map(|(standing, row)| MyRoom { room: room_of(row), standing }))
            });
            Ok(scanned(limit, after.is_some(), rows))
        }
    }

    /// Where a page of one of a room's lists of accounts begins, and its
    /// size; none if the room does not exist or nothing can follow the cursor.
    fn accounts_page(name: &String, first: Option<i32>, after: &Option<String>) -> Answer<Option<(std::ops::RangeInclusive<(String, AccountNumber)>, usize)>> {
        let start = accounts_after(after)?;
        let (Some(start), true) = (start, room_exists(name)) else { return Ok(None) };
        Ok(Some(((name.clone(), start)..=(name.clone(), AccountNumber::MAX), page_size(first))))
    }

    fn empty<T>(first: Option<i32>, after: &Option<String>) -> Connection<T> {
        page(page_size(first), after.is_some(), std::iter::empty())
    }

    fn room_exists(name: &String) -> bool {
        room_row(name).is_some()
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(request: HttpRequest, socket: Option<i32>, user: Option<AccountNumber>) -> Option<HttpReply> {
        assert_eq!(get_sender(), http_server::SERVICE, "permission denied: only 'http-server' may call serveSys");

        // A session of another host, or a request another app's page made
        // through the node, is told what anybody is told.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let via_another_app = request.headers.iter().any(|header| header.matches("X-Psibase-Via"));
        let user = (!via_another_app && request.host.eq_ignore_ascii_case(&format!("chat.{root}"))).then_some(user).flatten();

        // Who is asking and at which block are decided once, above.
        // `POST /pql` and `GET /pql-schema` are the queries; anything else
        // is a file of the site, which is kept in Files (the folder `site`).
        let status = status();
        let now = status.as_ref().map_or(0, |status| (status.current.time.ticks() / 1_000_000) as u32);
        let head_block = status.and_then(|status| status.head).map_or(0, |head| head.header.blockNum);
        let root = Query { user, now, head_block };
        serve_pql(&request, &root).or_else(|| psibase::serve_site(&request, "site"))
    }
}
