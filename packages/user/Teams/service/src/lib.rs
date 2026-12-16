//! The Teams app's account.
//!
//! NOTHING OF A TEAM IS HERE. Teams, channels, messages and invitations are
//! files in each member's OWN files, sealed, written and read by the app's
//! client plugin (`../client-plugin`) on the person's device. This service
//! has no table, no action that changes anything and no query. It exists
//! for one thing: the account `teams` has a site (`teams.<network>`), where
//! the pages, the client plugin and the terminal view are served from, and
//! which the store lists (the package's postinstall and postboot).

#[psibase::service(name = "teams")]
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
        // Every address is a file of the site, which is kept in Files (the folder `site`).
        psibase::serve_site(&request, "site")
    }
}

#[cfg(test)]
mod tests;
