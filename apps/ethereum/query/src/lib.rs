//! The Ethereum bridge's queries (`eth+1`): what a client shows of the
//! bridge, as ONE GraphQL schema served as pql and nothing else (see
//! `graphql.rs`). What is one account's (its deposits, its withdrawals,
//! what the bridge holds for it) is answered to that account and to nobody
//! else; what is the bridge's own (terms, coins with their counts, signers,
//! batches without their requests) is answered to anybody.
//!
//! There is no REST path and no query text door of its own. Nothing here
//! writes, builds a transaction or acts for an account.
pub mod graphql;
#[psibase::service(name = "eth+1")]
#[allow(non_snake_case)]
pub mod service {
    use psibase::*;

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            psibase::services::http_server::SERVICE,
            "Native HTTP server required"
        );
        // Who is asking, for what is one account's own: the session of
        // THIS app's host, and not a request another app's page made
        // through the node (`/proxy/eth/...`, which the node marks
        // `X-Psibase-Via`): that one carries that app's visitor, and is
        // answered as nobody.
        let root = psibase::services::http_server::Wrapper::call().rootHost(request.host.clone());
        let asking = (!request.headers.iter().any(|h| h.matches("X-Psibase-Via"))
            && request
                .host
                .eq_ignore_ascii_case(&format!("eth.{}", root.to_string_lossy())))
        .then_some(user)
        .flatten();
        None.or_else(|| serve_pql(&request, &crate::graphql::Query { user: asking }))
            // The app's folder: its page (under site/), and its plugin,
            // terminal view, listing and schemas from their places.
            .or_else(|| serve_site(&request, "site"))
    }
}
