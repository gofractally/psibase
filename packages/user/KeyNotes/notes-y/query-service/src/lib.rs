//! Key notes demonstration, app `notes-y`: its site (one page, its client plugin). It has no queries.

#[psibase::service(name = "notes-y+1")]
#[allow(non_snake_case)]
mod service {
    use psibase::services::http_server;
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
            http_server::SERVICE,
            "permission denied: only 'http-server' may call serveSys"
        );
        psibase::serve_site(&request, "site")
    }
}
