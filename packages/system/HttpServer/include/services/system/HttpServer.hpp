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
   };
   PSIO_REFLECT(PendingRequestRow, socket, owner, proxied)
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

   /// The host at which the home page is served besides the root host: the
   /// subdomain of the network's name. Set by the service that names the
   /// network (`branding`), absent until it does.
   struct HomepageHostRow
   {
      psibase::AccountNumber host;
      PSIO_REFLECT(HomepageHostRow, host)
   };
   using HomepageHostTable = psibase::Table<HomepageHostRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(HomepageHostTable)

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
   struct HttpServer : psibase::Service
   {
      static constexpr auto service          = psibase::AccountNumber("http");
      static constexpr auto commonApiService = psibase::AccountNumber("common-api");
      static constexpr auto commonApiPrefix  = "/common/";
      static constexpr auto homepageService  = psibase::AccountNumber("homepage");
      using Tables                           = psibase::ServiceTables<RegServTable, RedirectTable, HomepageHostTable>;

      using Session = psibase::SessionTables<PendingRequestTable>;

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
      /// the request is forwarded to `sites` for static hosting.
      ///
      /// Registered services may optionally:
      /// * Serve files via HTTP
      /// * Respond to RPC requests
      /// * Respond to GraphQL requests
      void registerServer(psibase::AccountNumber server);

      /// Returns the server registered for `service`, if any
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
      /// (gofractally/psibase#2311). Called by x-http. The same rules as
      /// serve: who the request is from is taken from its credentials, the
      /// identity gate applies, and the target service's server answers.
      /// There is no socket, so only what a server answers at once can be
      /// asked this way; nothing where there is no answer.
      std::optional<psibase::HttpReply> query(psibase::HttpRequest req);

      /// Returns the root host for a given host
      std::string rootHost(psio::pssz_view<std::string> host);

      /// The service a host is the host OF: who a request to it is made
      /// to, which is what a login token names (a token is for one app).
      /// The subdomain's account, with one exception: the home page. It is
      /// reached at the root host and at the subdomain of the network's
      /// name (`setHomepageHost`; until that is set, where its own
      /// subdomain is redirected), and there it is still the home page's
      /// service: which host
      /// a service is reached at is routing, not who it is. The empty
      /// account for a host that is not of this network.
      psibase::AccountNumber serviceOfHost(std::string host);

      /// Constructs a URL for a sibling subdomain under the same root host.
      /// If `keepTarget` is true, the original path and query are preserved;
      /// otherwise the URL points to the subdomain root.
      std::string getSiblingUrl(const psibase::HttpRequest& req,
                                std::optional<std::int32_t> socket,
                                psibase::AccountNumber      destination,
                                bool                        keepTarget);

      /// Configures the sender's subdomain to permanently redirect (HTTP 308) all
      /// requests to the `destination` subdomain under the same root host. `Location`
      /// URL preserves the original path and query.
      ///
      /// Precedence:
      ///   * Requests whose path starts with `/common/` are handled immediately by `common-api`.
      ///   * All other requests are redirected to the `destination` subdomain (if configured)
      ///     before any routing to the registered server (if any) or to `sites` for static content.
      ///
      /// A caller may not redirect to its own subdomain.
      void setRedirect(psibase::AccountNumber destination);

      /// Removes the redirect set with `setRedirect` for the sender's subdomain. No-op if none is set.
      void clearRedirect();

      /// Says at which subdomain the home page is served: the network's
      /// name. Only the service that names the network (`branding`) may.
      /// A login token for the home page is good at that host (see
      /// `serviceOfHost`).
      void setHomepageHost(psibase::AccountNumber host);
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
                method(rootHost, attr(host, utf8)),
                method(serviceOfHost, attr(host, utf8)),
                method(getSiblingUrl, req, socket, destination, keepTarget),
                method(setRedirect, destination),
                method(clearRedirect),
                method(setHomepageHost, host))

   PSIBASE_REFLECT_TABLES(HttpServer, HttpServer::Tables, HttpServer::Session)
}  // namespace SystemService
