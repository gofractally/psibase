//! The landing page's account, `www`.
//!
//! The network's front page is a site, and nothing of it is kept here:
//! this service has no table and no action that changes anything. It
//! exists for one question (gofractally/psibase#2438): a client plugin may
//! query only its own service, and the landing page's plugin must know
//! which of the network's apps are installed before it shows them. So this
//! service answers that, by asking `sites` whether an account's site has a
//! front page, and Files (`r-ipfs`) for a site that is kept there. There is no registry: an app that can be opened at
//! `<app>.<network>/` is one that is installed.
//!
//! Every other request to `www.<network>` is answered with the site: the
//! folder `site` of this account's files in Files (`serve_site`), as any
//! app's that keeps its site there. Nothing of www is in `sites`.

#[psibase::service(name = "www", query = "Query")]
#[allow(non_snake_case)]
pub mod service {
    use async_graphql::*;
    use psibase::services::sites::Wrapper as Sites;
    use psibase::*;

    #[derive(Default)]
    struct Query;

    #[Object]
    impl Query {
        /// Whether `account` is an app that can be opened on this network:
        /// its site has a front page.
        async fn installed(&self, account: AccountNumber) -> bool {
            if Sites::call()
                .getProps(account, psio::pssz::RawString(b"/index.html".to_vec()))
                .is_some()
            {
                return true;
            }
            // A site kept in Files (a package with `site-store = "files"`:
            // the wallet, the exchange, the resource service): the folder
            // `site` of the account's files, asked of `r-ipfs` where that
            // is installed, as the app's own server asks it. A site's
            // files are stored compressed and sent as stored: the question
            // takes Brotli, as the browser that will open the page does
            // (without it the answer is 406, which is no front page), and
            // only the page itself (200) counts.
            psibase::services::accounts::Wrapper::call().exists(psibase::services::r_ipfs::SERVICE)
                && psibase::services::r_ipfs::Wrapper::call()
                    .serveSite(
                        account,
                        "site".to_string(),
                        HttpRequest {
                            host: format!("{account}.x"),
                            method: "GET".to_string(),
                            target: psio::pssz::RawString(b"/index.html".to_vec()),
                            contentType: String::new(),
                            headers: vec![psibase::HttpHeader {
                                name: "Accept-Encoding".to_string(),
                                value: "br".to_string().into(),
                            }],
                            body: Vec::new(),
                        },
                    )
                    .is_some_and(|reply| reply.status == 200)
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        None.or_else(|| serve_graphql(&request, Query))
            .or_else(|| serve_site(&request, "site"))
    }
}

#[cfg(test)]
mod tests;
