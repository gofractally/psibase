//! `r-mail`: what is read of Mail's notices. ONE GraphQL schema, SERVED AS
//! pql AND NOTHING ELSE; anything else is a file of the app's own site,
//! kept in Files (the folder `site`).
//!
//! DEFAULT DENY, BY WHO ASKS. The asker is the signed-in account of the
//! request; with nobody signed in, and for a request another app's page
//! passed on (which the node hands on "from nobody": the guard is the
//! node's, as `packages/user/Mailbox/query-service/src/lib.rs` says at
//! length), nothing is answered. A notice is answered to the two accounts
//! it is between and to nobody else.
//!
//! This keeps rows from apps and from other accounts. IT DOES NOT KEEP
//! THEM FROM WHOEVER RUNS A NODE: they are chain state.
#![allow(non_snake_case)]

/// The most senders one request is given.
pub const MAX_PAGE: usize = 100;

#[psibase::service(name = "mail+1", query = "Query")]
mod service {
    use crate::MAX_PAGE;
    use mail::tables::*;
    use psibase::services::http_server;
    use psibase::*;

    const MAIL: AccountNumber = mail::Wrapper::SERVICE;

    #[derive(psio::GraphqlObject, Default)]
    struct NoticePage {
        /// Who has letters for the asker, by name's number.
        from: Vec<String>,
        has_next_page: bool,
        /// What to pass as `after` for the next page.
        end_cursor: String,
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    type Answer<T> = Result<T, String>;

    #[psio::graphql_object]
    impl Query {
        /// The accounts with a notice AT the asker, at most 100 at a time;
        /// `after`: the `endCursor` of the page before. Nobody signed in:
        /// none.
        fn notices(&self, after: Option<String>) -> Answer<NoticePage> {
            let Some(user) = self.user else {
                return Ok(NoticePage::default());
            };
            let start = match after.as_deref() {
                None | Some("") => 0,
                Some(text) => AccountNumber::from_exact(text)
                    .map_err(|_| "after is not a page's end".to_string())?
                    .value
                    .checked_add(1)
                    .ok_or("after is not a page's end")?,
            };
            let mut page = NoticePage::default();
            for notice in NoticeTable::with_service(MAIL)
                .get_index_pk()
                .range((user, AccountNumber::new(start))..)
                .take_while(|notice| notice.to == user)
            {
                if page.from.len() == MAX_PAGE {
                    page.has_next_page = true;
                    break;
                }
                page.end_cursor = notice.from.to_string();
                page.from.push(notice.from.to_string());
            }
            Ok(page)
        }

        /// Whether the asker's own notice is at `to`. Nobody signed in: false.
        fn noticed(&self, to: String) -> bool {
            let (Some(user), Ok(to)) = (self.user, AccountNumber::from_exact(&to)) else {
                return false;
            };
            NoticeTable::with_service(MAIL)
                .get_index_pk()
                .get(&(to, user))
                .is_some()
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
