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

#[psibase::service(name = "contacts")]
#[allow(non_snake_case)]
pub mod service {
    use async_graphql::*;
    use psibase::services::accounts::Wrapper as Accounts;
    use psibase::*;

    struct Query;

    #[Object]
    impl Query {
        /// Whether `account` is an account of this network.
        async fn exists(&self, account: AccountNumber) -> bool {
            Accounts::call().exists(account)
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(request: HttpRequest, socket: Option<i32>, user: Option<AccountNumber>) -> Option<HttpReply> {
        None.or_else(|| serve_graphql(&request, Query))
    }
}

#[cfg(test)]
mod tests;
