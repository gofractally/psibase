//! THE TERMS PAGE FOR AN ISSUER WITHOUT A SERVICE (gofractally/psibase#2404,
//! decision 33; `../TERMS-PAGE.md`).
//!
//! Every issuer serves its token's terms at
//! `https://<issuer>.<network>/token/<name or number>/terms`. An issuer
//! whose account runs a service answers that address from its own
//! `serveSys` (`tokens_terms::serve`). An issuer that is a plain account
//! has no code to answer with: it names THIS service as the server of
//! its host, once,
//!
//! ```text
//! http-server.registerServer("terms")      (sent by the issuer)
//! ```
//!
//! and from then on its host answers the terms pages of its tokens, and
//! everything else as before, from its site. The issuer's own text is a
//! file of its site (`/token/terms.txt`, or `/token/<name or number>/terms.txt`).
//!
//! This service holds nothing and decides nothing: the issuer is the
//! account of the host that was asked, and a token that is not that
//! account's is answered "not this issuer's token".
#![allow(non_snake_case)]

#[psibase::service(name = "terms")]
mod service {
    use psibase::*;

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        tokens_terms::serve(&request)
    }
}
