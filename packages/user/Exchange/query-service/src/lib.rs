pub mod gql;

/// The header the node puts on a request it hands on from another app's
/// host (`https://<app>/proxy/<this service>/<path>`), naming that app.
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// Whether the request was made by another app's page, through the node.
pub fn came_through_another_app(request: &psibase::HttpRequest) -> bool {
    request
        .headers
        .iter()
        .any(|header| header.matches(VIA_HEADER))
}

#[psibase::service(name = "exchange+1", query = "crate::gql::Query")]
#[allow(non_snake_case)]
pub mod service {
    use psibase::*;
    // What this service answers: GraphQL (`/graphql`, text) and pql
    // (`/pql`), which is what the exchange's client plugin asks. There is
    // no other read surface: the page is a view of the client plugin.
    #[action]
    fn serveSys(
        request: HttpRequest,
        _socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            psibase::services::http_server::SERVICE,
            "exchange::serveSys requires the native HTTP server"
        );
        let target = request.target.to_string_lossy();
        let (path, _) = target.split_once('?').unwrap_or((&target, ""));
        // An account's own lists are answered to that account, on this
        // service's own host, and not to a request another app's page made
        // through the node.
        if path == "/graphql" || path == "/pql" {
            let root =
                psibase::services::http_server::Wrapper::call().rootHost(request.host.clone());
            let root = root.to_string_lossy();
            let user = (!crate::came_through_another_app(&request)
                && request
                    .host
                    .eq_ignore_ascii_case(&format!("exchange.{root}")))
            .then_some(user)
            .flatten();
            let root = crate::gql::Query { user };
            return serve_pql(&request, &root).or_else(|| serve_graphql(&request, root));
        }
        // Everything else is a file of the site: the page, the client
        // plugin and the terminal view, in the folder `site` of this
        // app's files in Files (`ipfs`), which a package install switches
        // in the transaction that sets this service's code
        // (gofractally/psibase#2443).
        serve_action_templates::<exchange::Wrapper>(&request)
            .or_else(|| serve_pack_action::<exchange::Wrapper>(&request))
            .or_else(|| serve_site(&request, "site"))
    }
}
