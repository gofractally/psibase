//! THE QUERY SERVICE: the part of the app that answers questions.
//!
//! What it is. A second small program, stored under the account `<app>+1`
//! (for the app `todo`: `todo+1`). When a request arrives at the app's
//! host (`https://todo.<network>/graphql`), the node that received it runs
//! this code and sends back what it returns. Only that one node runs it,
//! and it is not part of any transaction.
//!
//! Why it exists. The service (../../service) changes the tables; this
//! reads them. A query changes nothing, so it needs no agreement between
//! nodes, costs its caller no transaction, and can be replaced without
//! touching the code that guards the data.
//!
//! What would go wrong without it. Nobody could see their list: an action
//! can write a row, but a page has no way to ask an action for it.
//!
//! THE TEACHING POINT HERE IS PRIVACY. A to-do list is private. The rows
//! are on the chain, yet the chain's interface gives them only to their
//! owner, because the one door to them is the query below and it checks
//! who is asking. Read `items`.
#![allow(non_snake_case)]

/// `name` is the account this query service runs as: the app's account
/// with `+1`. `./build.sh` writes it from `psibase.json`: change it there.
#[psibase::service(name = "todo+1")] // ACCOUNT (+1)
mod service {
    use async_graphql::{connection::Connection, *};
    use psibase::services::http_server;
    use psibase::*;
    use todo_service::tables::{Item, ItemTable};

    /// The largest page of items one request may ask for. Every query is
    /// bounded: a request must not be able to make a node read without end.
    const MAX_PAGE: i32 = 100;

    struct Query {
        /// WHO IS ASKING: the account the request's session belongs to, or
        /// nothing for a visitor who is not signed in. The NODE fills this
        /// in after checking the session itself; a request cannot say it.
        user: Option<AccountNumber>,
    }

    #[Object]
    impl Query {
        /// `owner`'s items, in the order they were added, a page at a time.
        ///
        /// Only `owner` may ask. Anyone else is refused, signed in or not.
        async fn items(
            &self,
            owner: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> async_graphql::Result<Connection<RawKey, Item>> {
            // THE PRIVACY CHECK. One comparison: is the account that is
            // asking the account whose list is asked for?
            //
            // Without these lines this query would hand any list to anyone
            // who typed its owner's name. Nothing else in the app would
            // stop that: the page shows "my" list only because it asks for
            // it, and a stranger does not have to use the page.
            if self.user != Some(owner) {
                return Err(async_graphql::Error::new(
                    "this list is private: only its owner may read it",
                ));
            }

            // A list is always returned in pages (a "connection"), never
            // whole. `subindex` walks only the rows whose key begins with
            // `owner`; the table's key (owner, id) is what makes that
            // possible.
            let page = |n: Option<i32>| n.map(|n| n.clamp(0, MAX_PAGE));
            let (first, last) = match (first, last) {
                (None, None) => (Some(MAX_PAGE), None),
                (first, last) => (page(first), page(last)),
            };
            TableQuery::subindex::<u32>(
                ItemTable::with_service(todo_service::SERVICE).get_index_pk(),
                &owner,
            )
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .query()
            .await
        }
    }

    /// The one action of a query service: the node calls it for every HTTP
    /// request to the app's host.
    #[action]
    fn serveSys(
        request: HttpRequest,
        _socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        // Only the node's HTTP service may call this. Otherwise any account
        // could send this action in a transaction and put whatever it
        // liked in `user`.
        if get_sender() != http_server::SERVICE {
            abort_message("only the HTTP service may call serveSys");
        }

        // `user` is the visitor of the HOST the request was sent to. That
        // is this app's host only if the request came to it directly.
        // A request passed on from another app's page carries that app's
        // visitor: it is answered as nobody.
        let passed_on = request
            .headers
            .iter()
            .any(|header| header.matches("X-Psibase-Via"));
        let user = if passed_on { None } else { user };

        // A request this service has no answer for is a request for a page:
        // `serve_site` answers it from the folder `site` of the account's
        // files, which is where a deploy puts the pages. WITHOUT THIS LINE
        // THE APP HAS NO PAGES: an account with a query service gets no site
        // behind its back, so every address would answer "not found".
        serve_graphql(&request, Query { user }).or_else(|| serve_site(&request, "site"))
    }
}
