//! The landing page's account, `www`.
//!
//! The network's front page is a site, and nothing of it is kept here:
//! this service has no table and no action that changes anything. It
//! exists for one question (gofractally/psibase#2438): a client plugin may
//! query only its own service, and the landing page's plugin must know
//! which of the network's apps are installed before it shows them. So this
//! service answers that, by asking `sites` whether an account's site has a
//! front page. There is no registry: an app that can be opened at
//! `<app>.<network>/` is one that is installed.
//!
//! Every other request to `www.<network>` is not answered here and goes on
//! to the site, as before.

#[psibase::service(name = "www")]
#[allow(non_snake_case)]
pub mod service {
    use async_graphql::*;
    use psibase::services::sites::Wrapper as Sites;
    use psibase::*;

    struct Query;

    #[Object]
    impl Query {
        /// Whether `account` is an app that can be opened on this network:
        /// its site has a front page.
        async fn installed(&self, account: AccountNumber) -> bool {
            Sites::call().getProps(account, psio::pssz::RawString(b"/index.html".to_vec())).is_some()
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
