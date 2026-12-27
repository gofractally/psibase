//! `producers+1`: what a page or a script reads of the producers
//! (gofractally/psibase#2484). Not built yet: the door answers nothing.
#![allow(non_snake_case)]

#[psibase::service(name = "producers+1")]
mod service {
    use psibase::*;

    #[action]
    fn serveSys(
        request: HttpRequest,
        _socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        None
    }
}

#[cfg(test)]
mod tests;
