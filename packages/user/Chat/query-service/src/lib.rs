//! Chat's queries.
//!
//! One GraphQL schema, served as pql and nothing else: a client compiles
//! its query text against the schema published at `/pql-schema` and posts
//! the compiled query to `/pql`; the answer is pssz (`psio::graphql`). No
//! query text is parsed here and no JSON is written: there is no `/graphql`.
//!
//! WHO MAY READ WHAT. The key directory is public, with whether an account
//! of a name exists (asked of Accounts), and so is the registry of rooms: a room's row, its members and its bans. An inbox, a mail and
//! the list of rooms an account joined are answered only when the
//! request's signed-in user is the user asked about, and the refusal is
//! the same words whatever the answer would have been.
//!
//! A CLOSED ROOM IS GONE AT ONCE. `closeRoom` removes the room's row and
//! only some of its membership and ban rows; the rest wait for `sweepRoom`,
//! and no event tells of their going. So every list is defined over rooms
//! that exist: the members and bans of a room that is gone are empty,
//! nobody is banned from it, and it is in nobody's `myRooms`. A client
//! applies the one event of the closing (`RoomChanged` with `present`
//! false) to all of them.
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
//! other to `room`, `rooms`, `searchRooms`, `roomBans` and `isBanned`. It
//! has no members on chain, so `roomMembers` of it is empty, its `members`
//! is 0 and it is in nobody's `myRooms`; and it is not in `featuredRooms`,
//! which is the order of the other rooms (a client shows it first itself,
//! under the network's name and logo: its `title` and `picture` are not
//! what is shown).
//!
//! Every query is a key lookup or one bounded page of a range.

#[psibase::service(name = "chat+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use chat::tables::{
        BanTable, BodyTable, FeaturedTable, InboxTable, KeysTable, MailHead, MailTable,
        MemberTable, RoomTable,
    };
    use chat_wire::limits::{a_room_name, name_byte, MAX_RECIPIENTS, ROOM_NAME_MAX};
    use psibase::services::{accounts, http_server};
    use psibase::*;
    use psio::graphql::{Connection, Edge, PageInfo};
    use std::ops::Bound;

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
    /// none. `accent`: a hue, 0 to 359. `admins`: in the order they were
    /// set. `public` is true and `keeper` is what was given.
    // (`public` and `keeper`: neither has any behaviour yet.)
    #[derive(psio::GraphqlObject)]
    pub struct Room {
        pub name: String,
        pub title: String,
        pub description: String,
        pub picture: String,
        pub accent: u32,
        pub creator: AccountNumber,
        pub admins: Vec<AccountNumber>,
        pub public: bool,
        pub created: u32,
        pub keeper: Option<AccountNumber>,
        pub members: u32,
        pub bans: u32,
    }

    /// An account of one of a room's lists: a member, or a banned account.
    #[derive(psio::GraphqlObject)]
    pub struct RoomAccount {
        pub room: String,
        pub account: AccountNumber,
    }

    fn room_of(row: chat::tables::Room) -> Room {
        Room {
            name: row.name,
            title: row.title,
            description: row.description,
            picture: psio::hex::to_hex_lower(&row.picture),
            accent: row.accent as u32,
            creator: row.creator,
            admins: row.admins,
            public: row.public,
            created: row.created,
            keeper: row.keeper,
            members: row.members,
            bans: row.bans,
        }
    }

    /// The room of this name; text that can be no room's name is no room's.
    fn room(name: &String) -> Option<Room> {
        if !a_room_name(name) {
            return None;
        }
        RoomTable::with_service(CHAT)
            .get_index_pk()
            .get(name)
            .map(room_of)
    }

    /// The rows of one page: `first`, held to the most a page has.
    fn page_size(first: Option<i32>) -> usize {
        first.map_or(DEFAULT_ROWS, |first| (first.max(0) as usize).min(MAX_ROWS))
    }

    /// One page of a list whose rows are all returned: up to `limit` of
    /// `rows` (which begin after the cursor), each with its cursor.
    fn page<T>(
        limit: usize,
        after: bool,
        mut rows: impl Iterator<Item = (String, T)>,
    ) -> Connection<T> {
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
        if after
            .as_deref()
            .is_some_and(|cursor| cursor.is_empty() || !name_text(cursor))
        {
            return Err(NOT_A_CURSOR.to_string());
        }
        Ok(())
    }

    /// One page of the rooms whose names begin with `prefix`, in the order
    /// of their names: one range of the rooms' own key. A cursor is a
    /// room's name.
    fn rooms_from(
        prefix: &str,
        first: Option<i32>,
        after: Option<String>,
    ) -> Answer<Connection<Room>> {
        name_cursor(&after)?;
        // A cursor before the prefix's range begins nothing sooner than the range.
        let start = match &after {
            Some(cursor) if cursor.as_str() >= prefix => Bound::Excluded(cursor.clone()),
            _ => Bound::Included(prefix.to_string()),
        };
        let rooms = RoomTable::with_service(CHAT);
        let index = rooms.get_index_pk();
        let rows = index
            .range((start, Bound::Unbounded))
            .take_while(|row| row.name.starts_with(prefix))
            .map(|row| (row.name.clone(), room_of(row)));
        Ok(page(page_size(first), after.is_some(), rows))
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
            Some(cursor) => id_of(cursor)
                .ok_or(NOT_A_CURSOR)?
                .checked_add(1)
                .map(AccountNumber::new),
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
        Some(u64::from_be_bytes(
            psio::hex::from_hex(cursor).ok()?.try_into().ok()?,
        ))
    }

    fn status() -> Option<StatusRow> {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key())
            .ok()
            .flatten()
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
                return Err(format!(
                    "permission denied: this is answered to '{user}' only, signed in to chat"
                ));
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
            let exists =
                keys.is_some() || (account.value != 0 && accounts::Wrapper::call().exists(account));
            Account {
                account,
                exists,
                keys,
            }
        }

        /// The mail of a head, if its time has not run out.
        fn mail_of(&self, head: MailHead) -> Option<Mail> {
            if chat::expired(head.expires, self.now) {
                return None;
            }
            let body = BodyTable::with_service(CHAT).get_index_pk().get(&head.id)?;
            Some(Mail {
                id: head.id,
                from: head.from,
                sent: head.sent,
                expires: head.expires,
                size: head.size,
                body: psio::hex::to_hex_lower(&body.body),
            })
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
            Ok(accounts
                .iter()
                .map(|account| self.keys_of(&table, *account))
                .collect())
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
            Ok(accounts
                .iter()
                .map(|account| self.account_of(&table, *account))
                .collect())
        }

        /// `user`'s mail that it has not acknowledged and whose time has
        /// not run out, oldest first (by id).
        /// The user only.
        // (When a mail's time runs out: see the top of this file.)
        ///
        /// A page has at most `first` mails (50 at most, 25 if not given)
        /// and at most 256 KiB of bodies. `pageInfo.endCursor` is where the
        /// next page continues (`after`): the last inbox row this page
        /// looked at, which may be an expired row that was left out, so a
        /// page can be short or even empty and still have a next page.
        /// Follow `hasNextPage`, not the number of rows.
        fn inbox(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            after: Option<String>,
        ) -> Answer<Connection<Mail>> {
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
                        if !chat::expired(head.expires, self.now)
                            && !edges.is_empty()
                            && bytes + size > MAX_PAGE_BYTES
                        {
                            more = true;
                            break;
                        }
                        if let Some(mail) = self.mail_of(head) {
                            bytes += size;
                            edges.push(Edge {
                                cursor: cursor(row.id),
                                node: mail,
                            });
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
            if InboxTable::with_service(CHAT)
                .get_index_pk()
                .get(&(user, id))
                .is_none()
            {
                return Ok(None);
            }
            Ok(MailTable::with_service(CHAT)
                .get_index_pk()
                .get(&id)
                .and_then(|head| self.mail_of(head)))
        }

        /// The room of this name; none if there is none.
        fn room(&self, name: String) -> Option<Room> {
            room(&name)
        }

        /// The rooms, the network's own among them, in the order of their
        /// names (of the names' bytes: a name comes before every name it
        /// begins). A page has at most `first` rooms (50 at most, 25 if
        /// not given); a cursor is a room's name.
        fn rooms(&self, first: Option<i32>, after: Option<String>) -> Answer<Connection<Room>> {
            rooms_from("", first, after)
        }

        /// The rooms in the featured order, without the network's own
        /// (which a client shows first by itself): the room with the most
        /// members first; of rooms with as many, the newest (`created`)
        /// first; of those made at the same time, the one whose name comes
        /// first. Paged as `rooms`; a cursor is a place in the order (16
        /// hex digits, then a name), not a room, and a room whose count
        /// changes between two pages can be met twice or missed.
        fn featuredRooms(
            &self,
            first: Option<i32>,
            after: Option<String>,
        ) -> Answer<Connection<Room>> {
            self.featured(first, after)
        }

        /// The rooms whose NAME begins with `prefix` (at most 32 of `a` to
        /// `z`, the digits and `-`; empty: every room), in the order of
        /// their names. Titles and descriptions are not searched.
        /// Paged as `rooms`.
        fn searchRooms(
            &self,
            prefix: String,
            first: Option<i32>,
            after: Option<String>,
        ) -> Answer<Connection<Room>> {
            if !name_text(&prefix) {
                return Err("a prefix is at most 32 characters of a room name".to_string());
            }
            rooms_from(&prefix, first, after)
        }

        /// The accounts that joined the room, in the order of their
        /// numbers; empty for a room that does not exist. Paged as
        /// `rooms`; a cursor is an account's number as 16 hex digits.
        /// (Empty for the network's own room: who is in it is who is
        /// connected, which the chain does not keep.)
        fn roomMembers(
            &self,
            name: String,
            first: Option<i32>,
            after: Option<String>,
        ) -> Answer<Connection<RoomAccount>> {
            self.room_accounts(name, first, after, false)
        }

        /// The accounts banned from the room: as `roomMembers`.
        fn roomBans(
            &self,
            name: String,
            first: Option<i32>,
            after: Option<String>,
        ) -> Answer<Connection<RoomAccount>> {
            self.room_accounts(name, first, after, true)
        }

        /// Whether `account` is banned from the room; false for a room
        /// that does not exist.
        fn isBanned(&self, name: String, account: AccountNumber) -> bool {
            room_exists(&name)
                && BanTable::with_service(CHAT)
                    .get_index_pk()
                    .get(&(name, account))
                    .is_some()
        }

        /// The rooms `user` joined (those it made among them; never the
        /// network's own, which nobody joins), in the order of their
        /// names. The user only.
        ///
        /// Paged as `inbox`: `pageInfo.endCursor` is the last membership
        /// this page looked at (a room's name), which may be of a room
        /// that was closed and is left out, so a page can be short and
        /// still have a next page. Follow `hasNextPage`.
        fn myRooms(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            after: Option<String>,
        ) -> Answer<Connection<Room>> {
            self.rooms_of(user, first, after)
        }
    }

    // The registry of rooms. Separate from the fields above only in the
    // source: psio takes one `graphql_object` block, so these are methods
    // the block's fields call.
    impl Query {
        fn room_accounts(
            &self,
            name: String,
            first: Option<i32>,
            after: Option<String>,
            banned: bool,
        ) -> Answer<Connection<RoomAccount>> {
            let start = accounts_after(&after)?;
            let limit = page_size(first);
            let (Some(start), true) = (start, room_exists(&name)) else {
                return Ok(page(limit, after.is_some(), std::iter::empty()));
            };
            let range = (name.clone(), start)..=(name.clone(), AccountNumber::MAX);
            let node = |account: AccountNumber| {
                (
                    account_cursor(account),
                    RoomAccount {
                        room: name.clone(),
                        account,
                    },
                )
            };
            Ok(if banned {
                let bans = BanTable::with_service(CHAT);
                let index = bans.get_index_pk();
                page(
                    limit,
                    after.is_some(),
                    index.range(range).map(|row| node(row.account)),
                )
            } else {
                let members = MemberTable::with_service(CHAT);
                let index = members.get_index_pk();
                page(
                    limit,
                    after.is_some(),
                    index.range(range).map(|row| node(row.account)),
                )
            })
        }

        fn rooms_of(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            after: Option<String>,
        ) -> Answer<Connection<Room>> {
            self.check_user(user)?;
            name_cursor(&after)?;
            let limit = page_size(first);
            let start = match &after {
                Some(cursor) => Bound::Excluded((user, cursor.clone())),
                None => Bound::Included((user, String::new())),
            };
            let mut edges: Vec<Edge<Room>> = Vec::new();
            let mut more = false;
            let mut last_seen = None;
            let members = MemberTable::with_service(CHAT);
            let index = members.get_index::<(AccountNumber, String)>(1);
            for (scanned, row) in index
                .range((start, Bound::Unbounded))
                .take_while(|row| row.account == user)
                .enumerate()
            {
                if edges.len() == limit || scanned == MAX_SCAN {
                    more = true;
                    break;
                }
                if let Some(node) = room(&row.room) {
                    edges.push(Edge {
                        cursor: row.room.clone(),
                        node,
                    });
                }
                last_seen = Some(row.room);
            }
            let page_info = PageInfo {
                has_previous_page: after.is_some(),
                has_next_page: more,
                start_cursor: edges.first().map(|edge| edge.cursor.clone()),
                end_cursor: last_seen,
            };
            Ok(Connection { edges, page_info })
        }

        fn featured(&self, first: Option<i32>, after: Option<String>) -> Answer<Connection<Room>> {
            let start = match &after {
                None => Bound::Unbounded,
                Some(cursor) => Bound::Excluded(featured_of(cursor).ok_or(NOT_A_CURSOR)?),
            };
            let order = FeaturedTable::with_service(CHAT);
            let rooms = RoomTable::with_service(CHAT);
            let index = order.get_index_pk();
            let rows = index.range((start, Bound::Unbounded)).filter_map(|row| {
                Some((
                    featured_cursor(&row),
                    room_of(rooms.get_index_pk().get(&row.name)?),
                ))
            });
            Ok(page(page_size(first), after.is_some(), rows))
        }
    }

    fn room_exists(name: &String) -> bool {
        a_room_name(name)
            && RoomTable::with_service(CHAT)
                .get_index_pk()
                .get(name)
                .is_some()
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            http_server::SERVICE,
            "permission denied: only 'http-server' may call serveSys"
        );

        // A session of another host, or a request another app's page made
        // through the node, is told what anybody is told.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let via_another_app = request
            .headers
            .iter()
            .any(|header| header.matches("X-Psibase-Via"));
        let user = (!via_another_app && request.host.eq_ignore_ascii_case(&format!("chat.{root}")))
            .then_some(user)
            .flatten();

        // Who is asking and at which block are decided once, above.
        // `POST /pql` and `GET /pql-schema` are the queries; anything else
        // is a file of the site, which is kept in Files (the folder `site`).
        let status = status();
        let now = status
            .as_ref()
            .map_or(0, |status| (status.current.time.ticks() / 1_000_000) as u32);
        let head_block = status
            .and_then(|status| status.head)
            .map_or(0, |head| head.header.blockNum);
        let root = Query {
            user,
            now,
            head_block,
        };
        serve_pql(&request, &root).or_else(|| psibase::serve_site(&request, "site"))
    }
}
