//! The contacts app's account.
//!
//! A user's contacts are NOT here: they are kept on the user's device by
//! the app's client plugin (`../client-plugin`), private to the user. This
//! service has no table and no action that changes anything. It exists for
//! two things:
//!
//! - the account `contacts` has a site (`contacts.<network>`), where the
//!   client plugin and the views are served from;
//! - a client plugin may query only its own service, and the plugin must
//!   know whether an account exists before it takes it as a contact: so
//!   this service answers that one question, by asking `accounts`.
//!
//! The question is one GraphQL field, served as pql and nothing else
//! (`psibase::serve_pql`: `POST /pql`, `GET /pql-schema`). No query text is
//! parsed here: the client's host compiles it against the published schema.

#[psibase::service(name = "contacts", query = "Query")]
#[allow(non_snake_case)]
pub mod service {
    use psibase::services::accounts::Wrapper as Accounts;
    use psibase::*;

    struct Query;

    #[psio::graphql_object]
    impl Query {
        /// Whether `account` is an account of this network.
        fn exists(&self, account: AccountNumber) -> bool {
            Accounts::call().exists(account)
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        // `POST /pql` and `GET /pql-schema` are the queries; anything else is a
        // file of the site, which is kept in Files (the folder `site`).
        serve_pql(&request, &Query).or_else(|| psibase::serve_site(&request, "site"))
    }
}

#[cfg(test)]
mod tests;
