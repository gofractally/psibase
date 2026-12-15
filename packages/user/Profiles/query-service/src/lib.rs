//! The profiles service's queries.
//!
//! One GraphQL schema, served as pql and nothing else (`psibase::serve_pql`:
//! `POST /pql`, `GET /pql-schema`). No query text is parsed here: a
//! client's host compiles it against the published schema, and a tool that
//! posts text to `/graphql` is answered by the node's virtual door.

#[psibase::service(name = "profiles+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use profiles::tables::Profile;
    use psibase::*;

    struct Query;

    #[psio::graphql_object]
    impl Query {
        fn profile(&self, account: AccountNumber) -> Option<Profile> {
            profiles::Wrapper::call().getProfile(account)
        }

        /// THE ACCOUNT'S PREFERRED PROVIDER: the origin of the node at which
        /// it can be reached (`https://node.example`); EMPTY: it has named
        /// none. Public. It follows `setProvider`, and needs no profile to
        /// have been set.
        fn provider(&self, account: AccountNumber) -> String {
            profiles::Wrapper::call().getProvider(account)
        }

        /// Where the account's picture is served on this service's own
        /// site (`/avatar/<account>`); EMPTY: it has none. A new account
        /// has none, so who shows a picture asks this first and asks for
        /// the picture only where there is one: the picture's address
        /// answers "not found" for every account without one, and a page
        /// that asked it for each account it showed logged an error for
        /// each (seen 2026-12-10, in the Wallet and in Forum). The picture
        /// is a file of this service's site, so whether there is one is
        /// read from the site's rows.
        fn avatar(&self, account: AccountNumber) -> String {
            let path = format!("/avatar/{account}");
            match psibase::services::sites::Wrapper::call()
                .getProps(profiles::SERVICE, path.clone().into())
            {
                Some(_) => path,
                None => String::new(),
            }
        }
    }

    #[action]
    #[allow(non_snake_case)]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        serve_pql(&request, &Query)
    }
}
