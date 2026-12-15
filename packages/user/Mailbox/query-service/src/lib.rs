//! `mailbox+1`: what is read of the chain's inbox and outbox. ONE GraphQL
//! schema, SERVED AS pql AND NOTHING ELSE; anything else is a file of the
//! app's own site, kept in Files (the folder `site`).
//!
//! DEFAULT DENY, BY WHO ASKS. The asker is the signed-in account of the
//! request; with nobody signed in, and for a request another app's page
//! passed on, nothing is answered. A slot is answered to the two accounts
//! it is between. A link is answered to its account, and to an account
//! that holds a slot FROM that account that has not expired: only a
//! receiver on the chain's inbox needs it, and anybody else could watch
//! an account's version and learn "this account just sent to somebody".
//! A slot past its expiry is answered by no query, swept or not.
//!
//! A REQUEST ANOTHER APP'S PAGE PASSED ON (`/proxy/<this service>/...` at
//! that app's host) HAS NO USER: the node's HTTP service hands it on "from
//! nobody" (`packages/system/HttpServer/src/HttpServer.cpp`: `proxied ?
//! {} : user`), and takes the mark `X-Psibase-Via` off whatever a client
//! sent. THAT IS WHERE THE GUARD LIVES. There is none here on purpose: no
//! request can reach `serveSys` with both a user and the mark, so a check
//! of the header here would be a branch no test can fail. The service's
//! tests ask through another app's host and hold the rule.
//!
//! This keeps rows from apps and from other accounts. IT DOES NOT KEEP
//! THEM FROM WHOEVER RUNS A NODE: they are chain state.
#![allow(non_snake_case)]

/// The most slots one request is given.
pub const MAX_PAGE: usize = 100;
/// The most rows one request reads to fill a page.
pub const MAX_SCAN: usize = 400;
/// The most links one request asks for.
pub const MAX_LINKS: usize = 64;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[psibase::service(name = "mailbox+1", query = "Query")]
mod service {
    use crate::{hex, MAX_LINKS, MAX_PAGE, MAX_SCAN};
    use mailbox::tables::*;
    use psibase::services::http_server;
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;

    const MAILBOX: AccountNumber = mailbox::Wrapper::SERVICE;

    /// A slot at the asker: `from` has something for it under its link.
    #[derive(psio::GraphqlObject, Clone)]
    struct SlotNode {
        from: String,
        /// Seconds since 1970.
        expires: u32,
    }

    #[derive(psio::GraphqlObject, Default)]
    struct SlotPage {
        /// By `from`.
        slots: Vec<SlotNode>,
        has_next_page: bool,
        /// What to pass as `after` for the next page.
        end_cursor: String,
    }

    /// The asker's own slot at `to`.
    #[derive(psio::GraphqlObject, Clone)]
    struct SentNode {
        to: String,
        expires: u32,
    }

    #[derive(psio::GraphqlObject, Clone)]
    struct LinkNode {
        account: String,
        /// The directory's content id, 36 bytes in hex.
        root: String,
        /// The host's account where it is pinned; "" for the chain's own Files.
        at: String,
        /// The number of the block that wrote it.
        version: u32,
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    type Answer<T> = Result<T, String>;

    fn now() -> u32 {
        let act = Transact::pack_from(get_service()).currentBlock();
        let header = call_or_abort(act.sender, act.service, act.method, &act.rawData, 0);
        use psibase::BlockHeaderPsszAccessors;
        let time = psio::PsszView::<BlockHeader>::trusted(&header).time();
        (i64::from_le_bytes(time.bytes()[..8].try_into().unwrap()) / 1_000_000) as u32
    }

    /// The slot (to, from), where it is there and has not expired.
    fn live(to: AccountNumber, from: AccountNumber, time: u32) -> Option<Slot> {
        SlotTable::with_service(MAILBOX)
            .get_index_pk()
            .get(&(to, from))
            .filter(|slot| slot.expires > time)
    }

    impl Query {
        /// `account`'s link, where the asker may read it.
        fn link_for(
            &self,
            asker: AccountNumber,
            account: AccountNumber,
            time: u32,
        ) -> Option<LinkNode> {
            if asker != account && live(asker, account, time).is_none() {
                return None;
            }
            let row = LinkTable::with_service(MAILBOX)
                .get_index_pk()
                .get(&account)?;
            Some(LinkNode {
                account: row.account.to_string(),
                root: hex(&row.root),
                at: if row.at.value == 0 {
                    String::new()
                } else {
                    row.at.to_string()
                },
                version: row.version,
            })
        }
    }

    #[psio::graphql_object]
    impl Query {
        /// The slots AT the asker that have not expired, by `from`, at
        /// most 100 at a time; `after`: the `endCursor` of the page
        /// before. Nobody signed in: none.
        fn mySlots(&self, after: Option<String>, first: Option<u32>) -> Answer<SlotPage> {
            let Some(user) = self.user else {
                return Ok(SlotPage::default());
            };
            let first = (first.unwrap_or(MAX_PAGE as u32) as usize).clamp(1, MAX_PAGE);
            let start = match after.as_deref() {
                None | Some("") => 0,
                Some(text) => AccountNumber::from_exact(text)
                    .map_err(|_| "after is not a page's end".to_string())?
                    .value
                    .checked_add(1)
                    .ok_or("after is not a page's end")?,
            };
            let time = now();
            let mut page = SlotPage::default();
            let table = SlotTable::with_service(MAILBOX);
            for (read, slot) in table
                .get_index_pk()
                .range((user, AccountNumber::new(start))..)
                .take_while(|slot| slot.to == user)
                .enumerate()
            {
                if page.slots.len() == first || read == MAX_SCAN {
                    page.has_next_page = true;
                    break;
                }
                page.end_cursor = slot.from.to_string();
                if slot.expires > time {
                    page.slots.push(SlotNode {
                        from: slot.from.to_string(),
                        expires: slot.expires,
                    });
                }
            }
            Ok(page)
        }

        /// The asker's own slot at `to`, where it is there and has not
        /// expired. What a sender looks at to learn that its notice was
        /// cleared or ran out.
        fn sentSlot(&self, to: String) -> Option<SentNode> {
            let to = AccountNumber::from_exact(&to).ok()?;
            let slot = live(to, self.user?, now())?;
            Some(SentNode {
                to: slot.to.to_string(),
                expires: slot.expires,
            })
        }

        /// `account`'s outbox link: to the account itself, and to an
        /// account holding a slot from it that has not expired. Anybody
        /// else, and nobody signed in: none (no link and no leave to read
        /// it are answered alike).
        fn link(&self, account: String) -> Option<LinkNode> {
            self.link_for(self.user?, AccountNumber::from_exact(&account).ok()?, now())
        }

        /// The same for up to 64 accounts: those the asker may read and
        /// that have a link, in the order asked.
        fn links(&self, accounts: Vec<String>) -> Answer<Vec<LinkNode>> {
            if accounts.len() > MAX_LINKS {
                return Err("at most 64 links are asked for at once".to_string());
            }
            let Some(user) = self.user else {
                return Ok(Vec::new());
            };
            let time = now();
            Ok(accounts
                .iter()
                .filter_map(|account| {
                    self.link_for(user, AccountNumber::from_exact(account).ok()?, time)
                })
                .collect())
        }
    }

    #[action]
    fn serveSys(
        request: HttpRequest,
        _socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if get_sender() != http_server::SERVICE {
            abort_message("only the HTTP service may call serveSys");
        }
        // (A request passed on from another app's page arrives with no user: the header comment.)
        serve_pql(&request, &Query { user }).or_else(|| psibase::serve_site(&request, "site"))
    }
}
