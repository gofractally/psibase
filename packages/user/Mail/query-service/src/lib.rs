//! ChainMail's queries.
//!
//! One GraphQL schema, served as pql and nothing else (`POST /pql`,
//! `GET /pql-schema`); anything else asked of this service is a file of the
//! app's site, kept in Files.
//!
//! WHO MAY READ WHAT. A pointer (`inbox`) and a knock are answered to the
//! signed-in account they are addressed to, and to nobody else. A BODY is
//! answered to a reader that still holds its pointer and to the sender:
//! this is the door at which the mailbox serves a sealed message to its
//! authenticated reader. A refusal is the same words whatever the answer
//! would have been. Whether an account of a name exists is public.
//!
//! EXPIRED ROWS ARE REFUSED: a message whose date has passed stays in the
//! tables until an action removes it, and no field returns it meanwhile
//! (`expires` greater than the time of the block the answer is read at,
//! `time`).
//!
//! Every query is a key lookup or one bounded page of a range.

#[psibase::service(name = "mail+1")]
#[allow(non_snake_case)]
mod service {
    use mail::limits::MAX_RECIPIENTS;
    use mail::tables::{BodyTable, InboxTable, KnockTable, MailHead, MailTable};
    use psibase::services::{accounts, http_server};
    use psibase::*;
    use psio::graphql::{Connection, Edge, PageInfo};

    const MAIL: AccountNumber = mail::SERVICE;

    /// The most pointers one page of an inbox has.
    pub const MAX_ROWS: usize = 100;
    pub const DEFAULT_ROWS: usize = 50;
    /// The most inbox rows one page looks at (expired rows are looked at and left out).
    pub const MAX_SCAN: usize = 400;
    /// The most knocks answered.
    pub const MAX_KNOCKS: usize = 100;

    const NOT_A_CURSOR: &str = "not a cursor of this list";

    type Answer<T> = Result<T, String>;

    /// A reader's pointer to a message: who sent it, where its body is
    /// kept (`provider`: an origin; empty: the network), the body's
    /// content id (SHA-256, hex) and size, and the sender's self-destruct date.
    #[derive(psio::GraphqlObject)]
    pub struct Pointer {
        pub id: u64,
        pub from: AccountNumber,
        pub provider: String,
        pub cid: String,
        pub size: u32,
        pub sent: u32,
        pub expires: u32,
    }

    #[derive(psio::GraphqlObject)]
    pub struct Account {
        pub account: AccountNumber,
        pub exists: bool,
    }

    /// `from` wants to write to the account asked about.
    #[derive(psio::GraphqlObject)]
    pub struct Knock {
        pub from: AccountNumber,
        pub to: AccountNumber,
        pub at: u32,
    }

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

    fn pointer(head: MailHead) -> Pointer {
        Pointer { id: head.id, from: head.from, provider: head.provider, cid: psio::hex::to_hex_lower(&head.cid), size: head.size, sent: head.sent, expires: head.expires }
    }

    struct Query {
        user: Option<AccountNumber>,
        now: u32,
        head_block: u32,
    }

    impl Query {
        fn check_user(&self, user: AccountNumber) -> Answer<()> {
            if self.user != Some(user) {
                return Err(format!("permission denied: this is answered to '{user}' only, signed in to mail"));
            }
            Ok(())
        }
    }

    #[psio::graphql_object]
    impl Query {
        /// The head block's number, as of this request.
        fn headBlock(&self) -> u32 {
            self.head_block
        }

        /// The block time this request was answered at, in seconds. A
        /// message with `expires` at or before it is not returned by any field.
        fn time(&self) -> u32 {
            self.now
        }

        /// Whether the network has accounts of these (up to 32) names, in the order asked. Public.
        fn accountsOf(&self, accounts: Vec<AccountNumber>) -> Answer<Vec<Account>> {
            if accounts.len() > MAX_RECIPIENTS {
                return Err("at most 32 accounts".to_string());
            }
            Ok(accounts.iter().map(|account| Account { account: *account, exists: account.value != 0 && accounts::Wrapper::call().exists(*account) }).collect())
        }

        /// `user`'s pointers: the messages addressed to it that it has not
        /// taken and whose date has not passed, oldest first (by id). The
        /// user only. `pageInfo.endCursor` is the last row this page looked
        /// at (which may be an expired one that was left out): follow
        /// `hasNextPage`, not the number of rows.
        fn inbox(&self, user: AccountNumber, first: Option<i32>, after: Option<String>) -> Answer<Connection<Pointer>> {
            self.check_user(user)?;
            let limit = first.map_or(DEFAULT_ROWS, |first| (first.max(0) as usize).min(MAX_ROWS));
            let start = match &after {
                None => Some(0),
                Some(cursor) => id_of(cursor).ok_or(NOT_A_CURSOR)?.checked_add(1),
            };
            let mut edges: Vec<Edge<Pointer>> = Vec::new();
            let mut more = false;
            let mut last_seen = None;
            if let Some(start) = start {
                let mails = MailTable::with_service(MAIL);
                let inboxes = InboxTable::with_service(MAIL);
                let index = inboxes.get_index_pk();
                for (scanned, row) in index.range((user, start)..=(user, u64::MAX)).enumerate() {
                    if edges.len() == limit || scanned == MAX_SCAN {
                        more = true;
                        break;
                    }
                    if let Some(head) = mails.get_index_pk().get(&row.id) {
                        if !mail::expired(head.expires, self.now) {
                            edges.push(Edge { cursor: cursor(row.id), node: pointer(head) });
                        }
                    }
                    last_seen = Some(row.id);
                }
            }
            let page_info = PageInfo { has_previous_page: after.is_some(), has_next_page: more, start_cursor: edges.first().map(|edge| edge.cursor.clone()), end_cursor: last_seen.map(cursor) };
            Ok(Connection { edges, page_info })
        }

        /// The sealed body of message `id`, as hex: to `user` if it is a
        /// reader that still holds its pointer, or the sender, and the
        /// date has not passed. None otherwise. The user only.
        fn body(&self, user: AccountNumber, id: u64) -> Answer<Option<String>> {
            self.check_user(user)?;
            let Some(head) = MailTable::with_service(MAIL).get_index_pk().get(&id) else { return Ok(None) };
            if mail::expired(head.expires, self.now) || !(head.from == user || head.to.contains(&user)) {
                return Ok(None);
            }
            Ok(BodyTable::with_service(MAIL).get_index_pk().get(&id).map(|row| psio::hex::to_hex_lower(&row.body)))
        }

        /// Of these (up to 100) ids, the messages `user` sent that are still kept:
        /// their heads. The user only.
        fn kept(&self, user: AccountNumber, ids: Vec<u64>) -> Answer<Vec<Pointer>> {
            self.check_user(user)?;
            if ids.len() > MAX_ROWS {
                return Err("at most 100 ids".to_string());
            }
            let mails = MailTable::with_service(MAIL);
            Ok(ids.iter().filter_map(|id| mails.get_index_pk().get(id)).filter(|head| head.from == user && !mail::expired(head.expires, self.now)).map(pointer).collect())
        }

        /// Who knocked at `user`'s door (at most 100, by name). The user only.
        fn knocks(&self, user: AccountNumber) -> Answer<Vec<Knock>> {
            self.check_user(user)?;
            let table = KnockTable::with_service(MAIL);
            let index = table.get_index_pk();
            Ok(index
                .range((user, AccountNumber::new(0))..=(user, AccountNumber::new(u64::MAX)))
                .filter(|row| !mail::expired(row.at + mail::limits::KNOCK_TTL, self.now))
                .take(MAX_KNOCKS)
                .map(|row| Knock { from: row.from, to: row.to, at: row.at })
                .collect())
        }

        /// At whose doors `user` knocked (at most 100). The user only.
        fn knocked(&self, user: AccountNumber) -> Answer<Vec<Knock>> {
            self.check_user(user)?;
            let table = KnockTable::with_service(MAIL);
            let index = table.get_index::<(AccountNumber, AccountNumber)>(1);
            Ok(index
                .range((user, AccountNumber::new(0))..=(user, AccountNumber::new(u64::MAX)))
                .filter(|row| !mail::expired(row.at + mail::limits::KNOCK_TTL, self.now))
                .take(MAX_KNOCKS)
                .map(|row| Knock { from: row.from, to: row.to, at: row.at })
                .collect())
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
        let user = (!via_another_app && request.host.eq_ignore_ascii_case(&format!("mail.{root}"))).then_some(user).flatten();

        let status = status();
        let now = status.as_ref().map_or(0, |status| (status.current.time.ticks() / 1_000_000) as u32);
        let head_block = status.and_then(|status| status.head).map_or(0, |head| head.header.blockNum);
        let root = Query { user, now, head_block };
        serve_pql(&request, &root).or_else(|| psibase::serve_site(&request, "site"))
    }
}
