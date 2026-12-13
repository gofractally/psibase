//! The profiles service's queries.
//!
//! One GraphQL schema, served as pql and nothing else (`psibase::serve_pql`:
//! `POST /pql`, `GET /pql-schema`). No query text is parsed here: a
//! client's host compiles it against the published schema, and a tool that
//! posts text to `/graphql` is answered by the node's virtual door.
//!
//! AN ACCOUNT'S PICTURE, `GET /avatar/<account>` (gofractally/psibase#2524).
//! The picture is not this app's: it is the file `apps/profiles/avatar` of
//! the ACCOUNT'S OWN files (`profiles::picture`), which the account writes,
//! pays for and removes. This service reads it from the file store and
//! answers with it ONLY WHERE ITS BYTES ARE A PICTURE (PNG, JPEG or WebP by
//! their first bytes, at most 100 KiB): the file is the account's, so
//! anything may be put there, and what is put there is shown on other
//! apps' pages (they ask for it through their own hosts,
//! `/proxy/profiles/avatar/<account>`: the reply is then of THEIR origin).
//! So the reply is made here, whole, and nothing of the file store's reply
//! but the bytes and the file's id is passed on:
//!
//!     Content-Type: image/png | image/jpeg | image/webp   (from the bytes)
//!     X-Content-Type-Options: nosniff                      (and read as nothing else)
//!     Content-Security-Policy: sandbox; default-src 'none' (opened by itself: a document that can do nothing)
//!     Cache-Control: no-cache                              (asked about each time; 304 where it is the same)
//!     ETag: "<the file's content id>"
//!
//! No `Set-Cookie`, no `Location`, no `Access-Control-Allow-Origin`: the
//! picture is shown (`<img>`), not read by a page of another origin.
//! Anything else at that path, nothing at it, or a name that is no
//! account: `404`, as text.

#[psibase::service(name = "profiles+1")]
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

        /// Where the account's picture is served on this service's own
        /// site (`/avatar/<account>`); EMPTY: it has none. A new account
        /// has none, so who shows a picture asks this first and asks for
        /// the picture only where there is one: the picture's address
        /// answers "not found" for every account without one, and a page
        /// that asked it for each account it showed logged an error for
        /// each (seen 2026-12-10, in the Wallet and in Forum). The picture
        /// is a file of the account's own files; "it has one" is said
        /// only where that file is a picture, so this and the address
        /// never disagree.
        fn avatar(&self, account: AccountNumber) -> String {
            match picture(account, "") {
                Some(_) => format!("/avatar/{account}"),
                None => String::new(),
            }
        }
    }

    /// The account's picture: its kind (`image/png`, ...), its bytes and
    /// the file's content id as the file store tags it (`"<id>"`). None:
    /// the account has no file at the picture's path, or what is there is
    /// not a picture (`profiles::picture::kind`), or is larger than one.
    ///
    /// Read through the file store's own door for a folder of an account's
    /// files (`ipfs+1`'s `serveSite`, as `serve_site` uses it): the folder
    /// is this app's folder in that account's files, the path the one
    /// file. Of its reply only a plain `200` with a body is taken: a file
    /// of more than one chunk (over 1 MiB: its reply names rows and has no
    /// bytes), a file stored compressed, a redirect, the folder's own
    /// index page and its "not found" are all "no picture".
    fn picture(account: AccountNumber, host: &str) -> Option<(&'static str, Vec<u8>, String)> {
        use profiles::picture::{kind, FILE, FOLDER, MAX_SIZE};
        // (Asked for as a client that takes Brotli: a file stored compressed
        // is then sent as it is stored and SAYS so, and is refused below.
        // Nothing is decoded for a picture: what an entry calls a Brotli
        // stream is whatever the account stored.)
        let asked = HttpRequest {
            host: host.to_string(),
            method: "GET".into(),
            target: format!("/{FILE}").as_str().into(),
            contentType: String::new(),
            headers: vec![HttpHeader::new("Accept-Encoding", "br")],
            body: Vec::new().into(),
        };
        let reply = psibase::services::r_ipfs::Wrapper::call().serveSite(account, FOLDER.to_string(), asked)?;
        let sent_as = |name: &str| reply.headers.iter().find(|h| h.matches(name)).map(|h| h.value.to_string_lossy().to_string());
        if reply.status != 200 || sent_as(psibase::SEND_ROWS_HEADER).is_some() || sent_as("Content-Encoding").is_some() || reply.body.len() > MAX_SIZE {
            return None;
        }
        let tag = sent_as("ETag")?;
        let kind = kind(&reply.body)?;
        Some((kind, reply.body.to_vec(), tag))
    }

    /// `GET /avatar/<account>` (and `HEAD`): see the head of this file.
    /// None: the path is not a picture's.
    fn serve_picture(request: &HttpRequest) -> Option<HttpReply> {
        let path = request.path();
        let name = path.strip_prefix("/avatar/")?;
        let common = || vec![HttpHeader::new("X-Content-Type-Options", "nosniff"), HttpHeader::new("Cache-Control", "no-cache")];
        let not_found = || HttpReply { status: 404, contentType: "text/plain".into(), body: b"Not found".to_vec().into(), headers: common() };
        if request.method != "GET" && request.method != "HEAD" {
            return Some(not_found());
        }
        let Some((kind, bytes, tag)) = AccountNumber::from_exact(name).ok().and_then(|account| picture(account, &request.host)) else {
            return Some(not_found());
        };
        let mut headers = common();
        headers.push(HttpHeader::new("Content-Security-Policy", "sandbox; default-src 'none'"));
        headers.push(HttpHeader::new("ETag", &tag));
        // The browser's copy is this one: no bytes again.
        if request.get_header("if-none-match").is_some_and(|held| held.split(',').any(|one| one.trim() == tag)) {
            return Some(HttpReply { status: 304, contentType: String::new(), body: Vec::new().into(), headers });
        }
        let body = if request.method == "HEAD" { Vec::new() } else { bytes };
        Some(HttpReply { status: 200, contentType: kind.into(), body: body.into(), headers })
    }

    #[action]
    #[allow(non_snake_case)]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        // The pages are the folder `site` of this account's files. An
        // account's picture (`/avatar/<account>`) is answered here, from
        // that account's own files, before the site is asked: no page of
        // the site is at that path.
        serve_pql(&request, &Query).or_else(|| serve_picture(&request)).or_else(|| serve_site(&request, "site"))
    }
}
