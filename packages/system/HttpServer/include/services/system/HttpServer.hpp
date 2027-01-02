#pragma once
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>

namespace SystemService
{
   struct PendingRequestRow
   {
      std::int32_t           socket;
      psibase::AccountNumber owner;
      // Set when the request came through another app's host
      // (`/proxy/<service>/...`): its reply is filtered when it is sent.
      std::optional<bool> proxied;
      // Set with it when the browser said the request is a picture being
      // drawn: what such a reply may be (http_detail::isProxiedPictureOnlyType).
      std::optional<bool> picture;
   };
   PSIO_REFLECT(PendingRequestRow, socket, owner, proxied, picture)
   using PendingRequestTable = psibase::Table<PendingRequestRow, &PendingRequestRow::socket>;
   PSIO_REFLECT_TYPENAME(PendingRequestTable)

   struct RegisteredServiceRow
   {
      psibase::AccountNumber service;
      psibase::AccountNumber server;
   };
   PSIO_REFLECT(RegisteredServiceRow, service, server)
   using RegServTable = psibase::Table<RegisteredServiceRow, &RegisteredServiceRow::service>;
   PSIO_REFLECT_TYPENAME(RegServTable)

   struct RedirectRow
   {
      psibase::AccountNumber account;
      psibase::AccountNumber destination;
   };
   PSIO_REFLECT(RedirectRow, account, destination)
   using RedirectTable = psibase::Table<RedirectRow, &RedirectRow::account>;
   PSIO_REFLECT_TYPENAME(RedirectTable)

   // An app that serves visitors who are not signed in (see `setPublic`).
   struct PublicRow
   {
      psibase::AccountNumber account;
   };
   PSIO_REFLECT(PublicRow, account)
   using PublicTable = psibase::Table<PublicRow, &PublicRow::account>;
   PSIO_REFLECT_TYPENAME(PublicTable)

   // The app the network's bare name leads to (see `setFrontPage`).
   struct FrontPageRow
   {
      psibase::AccountNumber app;
   };
   PSIO_REFLECT(FrontPageRow, app)
   using FrontPageTable = psibase::Table<FrontPageRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(FrontPageTable)

   // An app that offers a page at its own address (see `setOwnAddress`).
   struct OwnAddressRow
   {
      psibase::AccountNumber account;
   };
   PSIO_REFLECT(OwnAddressRow, account)
   using OwnAddressTable = psibase::Table<OwnAddressRow, &OwnAddressRow::account>;
   PSIO_REFLECT_TYPENAME(OwnAddressTable)

   /// The `http-server` service routes HTTP requests to the appropriate service
   ///
   /// See [C++ Web Services](../development/services/cpp-service/reference/web-services.md) or
   /// [Rust Web Services](../development/services/rust-service/reference/web-services.md) for more detail on routing,
   /// including how to write services which serve HTTP requests.
   ///
   /// #### serve export (not an action)
   ///
   /// This service has the following WASM exported function:
   ///
   /// ```c++
   /// extern "C" [[clang::export_name("serve")]] void serve()
   /// ```
   ///
   /// `psinode` calls this function on the `http-server` service whenever it receives
   /// an HTTP request that services may serve. This function does the actual routing.
   // The pql schema a service's server publishes (its `GET /pql-schema`),
   // as this node last read it, for the code the server had then; an empty
   // schema: it publishes none. A cache and nothing else: it is in the
   // session database, and is read again when the code's hash is another
   // (src/Graphql.cpp, the virtual `/graphql`).
   struct PqlSchemaRow
   {
      psibase::AccountNumber server;
      psibase::Checksum256   codeHash;
      std::vector<char>      schema;
   };
   PSIO_REFLECT(PqlSchemaRow, server, codeHash, schema)
   using PqlSchemaTable = psibase::Table<PqlSchemaRow, &PqlSchemaRow::server>;
   PSIO_REFLECT_TYPENAME(PqlSchemaTable)

   struct HttpServer : psibase::Service
   {
      static constexpr auto service          = psibase::AccountNumber("http");
      static constexpr auto commonApiService = psibase::AccountNumber("common-api");
      static constexpr auto commonApiPrefix  = "/common/";
      // Where the network's bare name leads until a front page is set
      // (setFrontPage): the dock. Its account, the same name as `dockHost`
      // (HttpServerRequest.hpp) and common-lib's `DOCK_APP` (dock.ts).
      static constexpr auto frontPageDefault = psibase::AccountNumber("home");
      using Tables                           = psibase::ServiceTables<RegServTable, RedirectTable, PublicTable, FrontPageTable, OwnAddressTable>;

      using Session = psibase::SessionTables<PendingRequestTable, PqlSchemaTable>;

      void sendProds(const psibase::Action& action);

      /// Indicates that the query is not expected to produce an immediate response
      /// Can be called inside `PSIBASE_SUBJECTIVE_TX`
      void deferReply(std::int32_t socket);
      /// Indicates that a reply will be produced by the current transaction/query/callback
      /// Can be called inside `PSIBASE_SUBJECTIVE_TX`
      void claimReply(std::int32_t socket);
      /// Sends a reply
      void sendReply(std::int32_t socket, psibase::HttpReply response);

      /// Allow another service to send a response to a socket
      ///
      /// The sender must be the current owner of the socket. As long as
      /// `service` does not handle the request, `giveSocket` can be
      /// reversed with `takeSocket`
      void giveSocket(std::int32_t socket, psibase::AccountNumber service);
      /// Take back ownership of a socket
      ///
      /// The socket must have been previously owned by the sender and
      /// neither `sendReply` nor `deferReplay` can have been called on it.
      ///
      /// Returns true if taking ownership was successful
      bool takeSocket(std::int32_t socket);

      /// Register sender's subdomain
      ///
      /// After any subdomain redirect (see `setRedirect`) and `/common/` paths are handled,
      /// `http-server` calls the registered server's `serveSys`. If there is no registered server,
      /// the request is forwarded to `sites` for static hosting; and where `sites` has nothing
      /// at that path either, it is answered from the folder `site` of the account's files in
      /// the `ipfs` service, if that is installed (packages/user/Ipfs/SITES.md). The order is:
      /// registered server, `sites`, the `site` folder, not found.
      ///
      /// Ahead of all of it, the redirect and the `/common/` paths included: nothing is
      /// served as an account that its owner froze (`accounts::ownerFreeze`), by whichever
      /// address a request came. A request at the account's subdomain gets status 404 and
      /// `<account> is frozen by its owner: its address answers nothing`, and neither its
      /// redirect, its registered server, `sites` nor its `site` folder is asked. The same
      /// for a query over the events socket (`query`), and for the account asked through
      /// another app's subdomain (`/proxy/<account>/`), also where the account named there
      /// redirects to the frozen one. `getServer` names no server for it. A request that a
      /// page of one app's subdomain makes of another's is refused before that, 403.
      ///
      /// A registered server serves static files from a folder of its account's files that it
      /// names itself, with `psibase::serveSite(request, folder)` (`serve_site` in Rust).
      ///
      /// Registered services may optionally:
      /// * Serve files via HTTP
      /// * Respond to RPC requests
      /// * Respond to GraphQL requests
      void registerServer(psibase::AccountNumber server);

      /// Returns the server registered for `service`, if any. None for an
      /// account that its owner froze (`accounts::ownerFreeze`): nothing is
      /// served as it, so no server answers for it.
      std::optional<psibase::AccountNumber> getServer(psibase::AccountNumber service);

      // Entry point for messages
      void recv(std::int32_t socket, psio::pssz_view<std::vector<char>> data, std::uint32_t flags);

      // Entry point for HTTP requests
      //
      // When x-http marks the request with the gate header (see
      // XHttp::gateHeader), a request with no session and no billing
      // identity is not passed to any app: page navigations are redirected
      // to the sign-in page and other requests get 401. The sign-in page,
      // /common/ and the login endpoints are exempt.
      void serve(std::int32_t socket, psibase::HttpRequest req);

      /// The reply `req` would get, for a request that did not arrive as an
      /// HTTP request of its own: a query sent over the events socket
      /// (gofractally/psibase#2311). Called by x-http. These rules of
      /// serve hold here: who the request is from is taken from its
      /// credentials; the identity gate applies; a request that a page of
      /// one app's host makes of another app's host is refused, 403, by
      /// the same one place (http_detail::betweenHosts; the page is the
      /// one that opened the socket, which x-events names in `Origin`:
      /// gofractally/psibase#3424); the subdomain of an account its owner
      /// froze answers nothing, in serve's words (see `registerServer`);
      /// and the target service's server answers. Not every rule of
      /// serve is here: that issue sets the
      /// two side by side (`/common/whoami` is answered by serve alone).
      /// There is no socket, so only what a server answers at once can be
      /// asked this way; nothing where there is no answer.
      std::optional<psibase::HttpReply> query(psibase::HttpRequest req);

      /// WHETHER THE RULE BETWEEN TWO APPS' HOSTS REFUSES A PAGE THE HOST
      /// OF `target` (gofractally/psibase#3424), and with what: the
      /// answer a request of that page to the service's host gets (403,
      /// http_detail::betweenHostsRefusal), or nothing where the rule
      /// lets it through. Nothing is served; the target's account is
      /// read for its name where the name is long.
      ///
      /// For x-events, by way of x-http, as `query` is. A message on the
      /// events socket that asks for a service's EVENTS (a `subscribe`)
      /// is asked by the page that opened the socket, as its query is,
      /// and is held to the same rule by the same one place
      /// (http_detail::betweenHosts); x-events asks this of the services
      /// a message names, up to the first that is refused, before it
      /// applies anything of the message, and reads no rule itself.
      ///
      /// `req` says where the request comes from, as a browser does: its
      /// `Origin` is the page that opened the socket. Its `host` is any
      /// host of this network, read for the network's root; the host
      /// asked is `target`'s own, which is put in its place here (an
      /// account's long name is not the spelling of its number, and this
      /// service is the one that reads it).
      std::optional<psibase::HttpReply> hostsRefusal(psibase::HttpRequest   req,
                                                     psibase::AccountNumber target);

      /// Returns the root host for a given host
      std::string rootHost(psio::pssz_view<std::string> host);

      /// Constructs a URL for a sibling subdomain under the same root host.
      /// If `keepTarget` is true, the original path and query are preserved;
      /// otherwise the URL points to the subdomain root. The URL has the
      /// port of the request's `Host` header where that is a number; any
      /// other text after the host's last colon is left out.
      std::string getSiblingUrl(const psibase::HttpRequest& req,
                                std::optional<std::int32_t> socket,
                                psibase::AccountNumber      destination,
                                bool                        keepTarget);

      /// Configures the sender's subdomain to redirect all requests to the
      /// `destination` subdomain under the same root host. The redirect is
      /// temporary and not kept by a browser (HTTP 307 with
      /// `Cache-Control: no-store`): the row can be changed or cleared, and
      /// the next request sees it. The method and the body are kept. The
      /// `Location` URL preserves the original path and query.
      ///
      /// Precedence: the redirect comes FIRST. Every request to the
      /// subdomain is redirected, those whose path starts with `/common/`
      /// included, before `common-api`, the registered server (if any), or
      /// the account's site is asked. Only the freeze of an account by its
      /// owner stands ahead of it: the subdomain of a frozen account
      /// answers nothing, its redirect included (see `registerServer`).
      ///
      /// A caller may not redirect to its own subdomain, nor to a
      /// sub-account, which has no subdomain.
      void setRedirect(psibase::AccountNumber destination);

      /// Removes the redirect set with `setRedirect` for the sender's subdomain. No-op if none is set.
      void clearRedirect();

      /// Says whether the sender's subdomain serves visitors who are not
      /// signed in (gofractally/psibase#2329).
      ///
      /// By default it does not: on a node that requires an identity, a
      /// page load with no account session is sent to the sign-in page, and
      /// the visitor pays for their own use once signed in. A public app
      /// answers such requests itself and they are the app's own: its
      /// account is who they are charged to. The service that answers is
      /// told nobody is asking (no user).
      void setPublic(bool isPublic);

      /// Whether `app` serves visitors who are not signed in.
      bool isPublic(psibase::AccountNumber app);

      /// Sets the app that the network's bare name (the root host, with no
      /// subdomain) leads to. Until it is set, that is `home`, the dock
      /// (`frontPageDefault`): the base system has no other front page.
      ///
      /// This is the network's choice, not an app's: only this service may
      /// set it (a boot package does, as this service). It moves the bare
      /// name and nothing else: unlike a redirect an app sets on its own
      /// subdomain, it leaves every app's own host serving that app. One
      /// thing more is true of the front page app: a browser tab at its
      /// own address is not sent into the dock (`setOwnAddress`).
      void setFrontPage(psibase::AccountNumber app);

      /// Says whether the sender's subdomain offers a page at its own
      /// address (gofractally/psibase#2892). By default it does not: a
      /// browser tab that opens an address of the subdomain is sent to
      /// the same place inside the dock, `home.<root>/@<app>/<path>`
      /// (303), which shows the app's page in a frame. The subdomain of
      /// an app that says it does is served to a tab as it is to a frame.
      /// A client that does not say it loads a tab's document
      /// (`Sec-Fetch-Dest: document`) is served at the app's own address
      /// either way. The whole rule:
      /// [HTTP requests](../specifications/app-architecture/http-requests.md#own-address-redirect).
      ///
      /// The dock says it of itself, and nothing is sent to it until it
      /// has: on a network where `home` has not said that it has a page
      /// at its own address, every app's address is served to a tab.
      ///
      /// An app says it for itself, in a row of its own: whether the app
      /// is public (`setPublic`) is another question. A sub-account,
      /// which has no subdomain, is refused.
      void setOwnAddress(bool ownAddress);

      /// Whether `app` offers a page at its own address (`setOwnAddress`).
      bool hasOwnAddress(psibase::AccountNumber app);
   };
   PSIO_REFLECT(HttpServer,
                method(sendProds, action),
                method(deferReply, socket),
                method(claimReply, socket),
                method(sendReply, socket, response),
                method(giveSocket, socket, service),
                method(takeSocket, socket),
                method(registerServer, server),
                method(getServer, service),
                method(recv, socket, data, flags),
                method(serve, socket, req),
                method(query, req),
                method(hostsRefusal, req, target),
                method(rootHost, attr(host, utf8)),
                method(getSiblingUrl, req, socket, destination, keepTarget),
                method(setRedirect, destination),
                method(clearRedirect),
                method(setPublic, isPublic),
                method(isPublic, app),
                method(setFrontPage, app),
                method(setOwnAddress, ownAddress),
                method(hasOwnAddress, app))

   PSIBASE_REFLECT_TABLES(HttpServer, HttpServer::Tables, HttpServer::Session)
}  // namespace SystemService
