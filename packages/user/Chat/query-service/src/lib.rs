//! Chat's queries.
//!
//! One GraphQL schema, served as pql and nothing else: a client compiles
//! its query text against the schema published at `/pql-schema` and posts
//! the compiled query to `/pql`; the answer is pssz (`psio::graphql`). No
//! query text is parsed here and no JSON is written: there is no `/graphql`.
//!
//! WHO MAY READ WHAT. The key directory is public. An inbox and a mail are
//! answered only when the request's signed-in user is the user asked
//! about, and the refusal is the same words whatever the answer would have
//! been.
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
//! Every query is a key lookup or one bounded page of a range.

#[psibase::service(name = "chat+1")]
#[allow(non_snake_case)]
mod service {
    use chat::tables::{BodyTable, InboxTable, KeysTable, MailHead, MailTable};
    use chat_wire::limits::MAX_RECIPIENTS;
    use psibase::services::http_server;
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
