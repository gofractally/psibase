//! The profiles service's queries, and an account's picture.
//!
//! One GraphQL schema, served as pql and nothing else (`psibase::serve_pql`:
//! `POST /pql`, `GET /pql-schema`). No query text is parsed here: a
//! client's host compiles it against the published schema, and a tool that
//! posts text to `/graphql` is answered by the node's virtual door.
//!
//! AN ACCOUNT'S PICTURE IS ANSWERED HERE, AT `/avatar/<account>` OF THIS
//! APP'S OWN HOST, to anybody (a reader needs no account), though the
//! picture is not kept by this app: it is the file `picture` of this app's
//! folder in the account's OWN files (the Files app, `ipfs`), and the
//! profiles service holds only which file it is (`AvatarTable`). No view
//! is given an address of the Files app.
//!
//! AN ACCOUNT HAS A PICTURE ONLY WHERE THE FILE IT NAMED IS STILL THE FILE
//! AT THAT PLACE (`profiles::shown_picture`: the service's row, and the
//! file store asked what is at the place now). The file is the account's
//! and may be replaced or taken out by any means; what is there then is
//! not the picture until the account says so again. `avatar(account)` and
//! the address go by that ONE rule: the query never names an address that
//! would say "not found".
//!
//! THE BYTES ARE A STRANGER'S, though the service read how they begin
//! before it recorded the file, and the client plugin before it stored it.
//! A reply must do no harm when a page draws it or a person opens the
//! address. So:
//!
//! - ITS TYPE IS READ FROM HOW ITS BYTES BEGIN, and it is one of four
//!   (PNG, JPEG, GIF, WebP: `profiles::picture_type`), or nothing is
//!   served. The file's name, what the file store would call it and what
//!   the request asks for are never used. A drawing (SVG) and a page are
//!   text, and are not served.
//! - THE REPLY CAN NEVER RUN AS A PAGE: `X-Content-Type-Options: nosniff`
//!   (the type stated is the type it is taken as) and
//!   `Content-Security-Policy: sandbox; default-src 'none'` (opened by
//!   itself, it runs nothing and loads nothing). Both are set by this
//!   app (`profiles::picture_reply`), whatever the file store's own reply
//!   carried.
//!
//! Everything else is this app's own "not found": no row, no file, another
//! file, another kind of file.

#[psibase::service(name = "profiles+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use profiles::tables::Profile;
    use psibase::*;

    struct Query;

    #[psio::graphql_object]
    impl Query {
        fn profile(&self, account: AccountNumber) -> Option<Profile> {
            profiles::Wrapper::call().getProfile(account)
        }

        /// THE ACCOUNT'S PREFERRED PROVIDER: the origin of the node at which
        /// it can be reached (`https://node.example`); EMPTY: it has named
        /// none. Public. It follows `setProvider`, and needs no profile to
        /// have been set.
        fn provider(&self, account: AccountNumber) -> String {
            profiles::Wrapper::call().getProvider(account)
        }

        /// Where the account's picture is served on this service's own
        /// site (`/avatar/<account>`); EMPTY: it has none. A new account
        /// has none, so who shows a picture asks this first and asks for
        /// the picture only where there is one.
        // The picture's address answers "not found" for every account
        // without one, and a page that asked it for each account it showed
        // logged an error for each (seen 2026-12-10, in the Wallet and in
        // Forum). And a page that draws the address it is given, with
        // nothing drawn in its place where it does not load, shows a
        // broken picture. So the answer is the address only where the
        // address serves: the rule the address itself goes by.
        fn avatar(&self, account: AccountNumber) -> String {
            match profiles::shown_picture(account) {
                Some(_) => format!("/avatar/{account}"),
                None => String::new(),
            }
        }
    }

    /// The picture of the account `name` names, for `request`. None:
    /// there is none to serve (the head of this file).
    fn picture(request: &HttpRequest, name: &str) -> Option<HttpReply> {
        let account = AccountNumber::from_exact(name).ok()?;
        // Only the file the account said is its picture.
        let id = profiles::shown_picture(account)?;
        // That file, as the file store answers it to this app and no other
        // (GET and HEAD; `304` where the request names the file it has).
        let file = psibase::services::r_ipfs::Wrapper::call().serveAppFile(
            profiles::SERVICE,
            account,
            profiles::PICTURE_FILE.to_string(),
            request.clone(),
        )?;
        profiles::picture_reply(&id, file)
    }

    #[action]
    #[allow(non_snake_case)]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        // (`/avatar/...` is answered here whatever it names: left
        // unanswered, the node would ask `sites`, where this app's pages
        // are, for a file of that name.)
        if let Some(name) = request.path().strip_prefix("/avatar/") {
            return Some(picture(&request, name).unwrap_or_else(|| HttpReply {
                status: 404,
                contentType: "text/plain".to_string(),
                body: b"no picture".to_vec(),
                headers: Vec::new(),
            }));
        }
        serve_pql(&request, &Query)
    }
}
