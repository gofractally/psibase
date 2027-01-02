// TODO: tables

use crate as psibase;
use crate::{account, AccountNumber};

pub const COMMON_API_SERVICE: AccountNumber = account!("common-api");
/// Where the network's bare name leads until a front page is set
/// (`setFrontPage`): the dock's account. The service's `frontPageDefault`.
pub const FRONT_PAGE_DEFAULT: AccountNumber = account!("home");

#[crate::service(name = "http", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::{AccountNumber, Action, HttpReply, HttpRequest};

    #[action]
    fn sendProds(action: Action) {
        unimplemented!()
    }

    /// Indicates that the query is not expected to produce an immediate response
    /// Can be called inside `PSIBASE_SUBJECTIVE_TX`
    #[action]
    fn deferReply(socket: i32) {
        unimplemented!()
    }

    /// Indicates that a reply will be produced by the current transaction/query/callback
    /// Can be called inside `PSIBASE_SUBJECTIVE_TX`
    #[action]
    fn claimReply(socket: i32) {
        unimplemented!()
    }

    /// Sends a reply
    #[action]
    fn sendReply(socket: i32, response: HttpReply) {
        unimplemented!()
    }

    /// Allow another service to send a response to a socket
    ///
    /// The sender must be the current owner of the socket. As long as
    /// `service` does not handle the request, `giveSocket` can be
    /// reversed with `takeSocket`
    #[action]
    fn giveSocket(socket: i32, service: AccountNumber) {
        unimplemented!()
    }

    /// Take back ownership of a socket
    ///
    /// The socket must have been previously owned by the sender and
    /// neither `sendReply` nor `deferReplay` can have been called on it.
    ///
    /// Returns true if taking ownership was successful
    #[action]
    fn takeSocket(socket: i32) -> bool {
        unimplemented!()
    }

    /// Register sender's subdomain
    ///
    /// After any subdomain redirect (see `setRedirect`) and `/common/` paths are handled,
    /// `http-server` calls the registered server's `serveSys`. If there is no registered server,
    /// the request is forwarded to `sites` for static hosting.
    ///
    /// Ahead of all of it: nothing is served as an account that its owner froze
    /// (`accounts::ownerFreeze`). A request at its subdomain, or for it through another
    /// app's (`/proxy/<account>/`), gets status 404 and `<account> is frozen by its
    /// owner: its address answers nothing`, and `getServer` names no server for it.
    ///
    /// Registered services may optionally:
    /// * Serve files via HTTP
    /// * Respond to RPC requests
    /// * Respond to GraphQL requests
    #[action]
    fn registerServer(server: AccountNumber) {
        unimplemented!()
    }

    /// Returns the server registered for `service`, if any. None for an
    /// account that its owner froze (`accounts::ownerFreeze`).
    #[action]
    fn getServer(service: AccountNumber) -> Option<AccountNumber> {
        unimplemented!()
    }

    /// Entry point for messages
    #[action]
    fn recv(socket: i32, data: Vec<u8>, flags: u32) {
        unimplemented!()
    }
    /// Entry point for HTTP requests
    #[action]
    fn serve(socket: i32, req: HttpRequest) {
        unimplemented!()
    }

    /// The reply `req` would get, for a request that did not arrive as an
    /// HTTP request of its own (a query sent over the events socket).
    /// Called by x-http.
    #[action]
    fn query(req: HttpRequest) -> Option<HttpReply> {
        unimplemented!()
    }

    /// Whether the rule between two apps' hosts refuses the page that
    /// `req` names in its `Origin` the host of `target`, and with what:
    /// the answer a request of that page to the service's host gets
    /// (403), or nothing. Called by x-http, for x-events.
    #[action]
    fn hostsRefusal(req: HttpRequest, target: AccountNumber) -> Option<HttpReply> {
        unimplemented!()
    }

    /// Returns the root host for a given host
    #[action]
    fn rootHost(host: String) -> psio::pssz::RawString {
        unimplemented!()
    }

    /// Constructs a URL for a sibling subdomain under the same root host.
    /// If `keepTarget` is true, the original path and query are preserved;
    /// otherwise the URL points to the subdomain root. The URL has the
    /// port of the request's `Host` header where that is a number; any
    /// other text after the host's last colon is left out.
    #[action]
    fn getSiblingUrl(
        req: HttpRequest,
        socket: Option<i32>,
        destination: AccountNumber,
        keepTarget: bool,
    ) -> psio::pssz::RawString {
        unimplemented!()
    }

    /// Configures the sender's subdomain to redirect all requests to the
    /// `destination` subdomain under the same root host. The redirect is
    /// temporary and not kept by a browser (HTTP 307 with
    /// `Cache-Control: no-store`): the row can be changed or cleared, and the
    /// next request sees it. `Location` preserves the original path and query.
    ///
    /// Precedence: the redirect comes FIRST. Every request to the
    /// subdomain is redirected, those whose path starts with `/common/`
    /// included, before `common-api`, the registered server (if any), or
    /// the account's site is asked. Only the freeze of an account by its
    /// owner stands ahead of it (see `registerServer`).
    ///
    /// A caller may not redirect to its own subdomain, nor to a sub-account (it has none).
    #[action]
    fn setRedirect(destination: AccountNumber) {
        unimplemented!()
    }

    /// Removes the redirect set with `setRedirect`. No-op if none is set.
    #[action]
    fn clearRedirect() {
        unimplemented!()
    }

    /// Says whether the sender's subdomain serves visitors who are not
    /// signed in.
    ///
    /// By default it does not: on a node that requires an identity, a page
    /// load with no account session is sent to the sign-in page. A public
    /// app answers such requests itself, and they are charged to the app's
    /// own account. The service that answers is told nobody is asking.
    #[action]
    fn setPublic(isPublic: bool) {
        unimplemented!()
    }

    /// Whether `app` serves visitors who are not signed in.
    #[action]
    fn isPublic(app: AccountNumber) -> bool {
        unimplemented!()
    }

    /// Sets the app that the network's bare name (the root host, with no
    /// subdomain) leads to. Until it is set, that is `home`, the dock: the
    /// base system has no other front page. Only this service may set it.
    /// It moves the bare name and nothing else: every app's own host goes
    /// on serving that app. One thing more is true of the front page app:
    /// a browser tab at its own address is not sent into the dock
    /// (`setOwnAddress`).
    #[action]
    fn setFrontPage(app: AccountNumber) {
        unimplemented!()
    }

    /// Says whether the sender's subdomain offers a page at its own
    /// address. By default it does not: a browser tab that opens an
    /// address of the subdomain is sent to the same place inside the
    /// dock, `home.<root>/@<app>/<path>` (303), which shows the app's page
    /// in a frame. The subdomain of an app that says it does is served to
    /// a tab as it is to a frame. A client that does not say it loads a
    /// tab's document (`Sec-Fetch-Dest: document`) is served at the app's
    /// own address either way. The whole rule is in the book, under
    /// "HTTP requests"
    /// (doc/src/specifications/app-architecture/http-requests.md).
    ///
    /// The dock says it of itself, and nothing is sent to it until it
    /// has: on a network where `home` has not said that it has a page at
    /// its own address, every app's address is served to a tab.
    ///
    /// An app says it for itself, in a row of its own: whether the app is
    /// public (`setPublic`) is another question. A sub-account, which has
    /// no subdomain, is refused.
    #[action]
    fn setOwnAddress(ownAddress: bool) {
        unimplemented!()
    }

    /// Whether `app` offers a page at its own address (`setOwnAddress`).
    #[action]
    fn hasOwnAddress(app: AccountNumber) -> bool {
        unimplemented!()
    }
}
