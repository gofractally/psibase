#pragma once

#include <psibase/Service.hpp>
#include <psibase/SocketInfo.hpp>
#include <psibase/Table.hpp>
#include <services/system/HttpServer.hpp>

namespace LocalService
{
   using SystemService::RegisteredServiceRow;
   using SystemService::RegServTable;

   enum class SocketType : std::uint8_t
   {
      http,
      handshake,
      websocket,
   };

   struct ResponseHandlerRow
   {
      std::int32_t           socket;
      SocketType             type;
      psibase::AccountNumber service;
      psibase::MethodNumber  method;
      psibase::MethodNumber  err;
      PSIO_REFLECT(ResponseHandlerRow, socket, type, service, method, err)
   };
   using ResponseHandlerTable = psibase::Table<ResponseHandlerRow, &ResponseHandlerRow::socket>;
   PSIO_REFLECT_TYPENAME(ResponseHandlerTable)

   /// A request whose reply is sent later, by the service that owns its
   /// socket (`autoClose(socket, false)`): kept here, in this service's
   /// session tables, until that service sends the reply.
   struct HeldRequestRow
   {
      std::int32_t           socket;
      psibase::AccountNumber owner;
      /// Set when the request carried a sign-in token that was passed
      /// over (gofractally/psibase#2817): the reply says so when it is
      /// sent, by a run that never saw the request. Read when the request
      /// came, kept with it, and nothing any service gives or changes.
      std::optional<bool> tokenPassedOver;
   };
   PSIO_REFLECT(HeldRequestRow, socket, owner, tokenPassedOver)
   using HeldRequestTable = psibase::Table<HeldRequestRow, &HeldRequestRow::socket>;
   PSIO_REFLECT_TYPENAME(HeldRequestTable)

   /// Node policy: when `required` is set, requests to chain services must
   /// carry a session (an account or a guest) before any app code runs.
   /// The row is what an admin set (PUT /identity_gate). With no row a
   /// node requires it, unless it is a test node (XAdmin::isTestNode),
   /// which does not: `identityGate` in XHttp.cpp is the one reader.
   struct IdentityGateRow
   {
      bool required = false;
      PSIO_REFLECT(IdentityGateRow, required)
   };
   using IdentityGateTable = psibase::Table<IdentityGateRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(IdentityGateTable)

   /// Node policy: whether a request that arrives without TLS is refused.
   /// On unless an operator turns it off. See `insecureTransport` in
   /// XHttp.cpp for exactly which requests count.
   struct TransportPolicyRow
   {
      bool requireHttps = true;
      PSIO_REFLECT(TransportPolicyRow, requireHttps)
   };
   using TransportPolicyTable = psibase::Table<TransportPolicyRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(TransportPolicyTable)

   /// Entry point for sockets
   struct XHttp : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-http"};

      static constexpr auto commonService = psibase::AccountNumber("x-common");
      static constexpr auto commonPrefix  = "/common/";

      using Subjective = psibase::SubjectiveTables<RegServTable, IdentityGateTable, TransportPolicyTable>;

      /// A request over the UNIX socket of a TEST node (--insecure-test-mode:
      /// the one connection that is an admin's by itself, XAdmin::isAdmin)
      /// that carries this header and no forwarding header skips the
      /// identity gate. On any other node, and on any TCP connection, it
      /// does nothing. The header is removed from every request before it
      /// reaches a chain service.
      static constexpr auto localBypassHeader = "x-psibase-local";

      /// Set by this service, and only by it, on a request the chain's
      /// HTTP service must not pass to an app without a session. Removed
      /// from every incoming request first.
      static constexpr auto gateHeader = "x-psibase-require-identity";

      using Session = psibase::SessionTables<HeldRequestTable, ResponseHandlerTable>;

      static psibase::AccountNumber getService(std::string_view host, std::string_view rootHost)
      {
         if (host.size() > rootHost.size() + 1 && host.ends_with(rootHost) &&
             host[host.size() - rootHost.size() - 1] == '.')
         {
            std::string_view serviceName(host);
            serviceName.remove_suffix(rootHost.size() + 1);
            return psibase::AccountNumber{serviceName};
         }
         return {};
      }
      static psibase::AccountNumber getService(const psibase::HttpRequest& req);
      static psibase::AccountNumber getService(psio::pssz_view<psibase::HttpRequest> req);

      /// Sends a message to a socket
      ///
      /// HTTP sockets should use sendReply, instead.
      ///
      /// With `psibase::WebSocketFlags::close` nothing is sent as a
      /// message: `data` is the payload of the socket's close frame
      /// (`psibase::closePayload(code, reason)`, a code of 4000 to 4999),
      /// and the socket is closed as `asyncClose` closes one. The client
      /// is sent what the socket had accepted, then the close frame with
      /// that code and reason.
      void send(std::int32_t socket, psio::pssz_view<std::vector<char>> data, std::uint32_t flags);

      /// Sends an HTTP request and returns the new socket
      ///
      /// Must be followed by `setCallback(socket, callback, err)`, or the
      /// socket will be closed when the current context exits. When the response
      /// is available, it will be passed to `sender::callback(socket, reply)`.
      /// If the the request fails without a response, calls `sender::err(socket)`
      std::int32_t sendRequest(psibase::HttpRequest                   request,
                               std::optional<psibase::TLSInfo>        tls,
                               std::optional<psibase::SocketEndpoint> endpoint);

      /// Opens a websocket connection and returns the new socket
      ///
      /// Must be followed by `setCallback(socket, callback, err)`, or the
      /// socket will be closed when the current context exits. The
      /// request method must be GET. The required headers for the websocket
      /// handshake will be added to the request if they are not already
      /// provided. If the connection is successfully established, calls
      /// `sender::callback(socket, reply)`. If the request fails without
      /// a response, calls `sender::err(socket, nullopt)`. If the response
      /// does not complete a websocket handshake, calls
      /// `sender::err(socket, optional(reply))`
      std::int32_t websocket(psibase::HttpRequest                   request,
                             std::optional<psibase::TLSInfo>        tls,
                             std::optional<psibase::SocketEndpoint> endpoint);

      /// Enables or disables automatic closing of the socket
      /// when the transaction context exits
      ///
      /// Can be called inside `PSIBASE_SUBJECTIVE_TX`
      void autoClose(std::int32_t socket, bool value);

      /// Allow another service to send a response to a socket
      ///
      /// Auto-close must be enabled and the current owner of the
      /// socket must be the sender. If local is false, then the
      /// reply is expected to come through http-server.
      void giveSocket(std::int32_t socket, psibase::AccountNumber service, bool local);

      /// Take back ownership of a socket
      ///
      /// autoClose must not have been disabled after the sender called
      /// `giveSocket`. local must be true if it was true for the corresponding
      /// call to `giveSocket`.
      ///
      /// Returns true if taking ownership was successful
      bool takeSocket(std::int32_t socket, bool local);

      /// Sends an HTTP response
      ///
      /// The socket must have autoClose enabled
      void sendReply(std::int32_t socket, psibase::HttpReply response);

      /// Accepts a websocket connection
      ///
      /// The response must be a
      /// valid websocket handshake for the request. Must be
      /// followed by `setCallback(socket, callback, err)`, or the
      /// socket will be closed when the current context exits.
      void accept(std::int32_t socket, psibase::HttpReply reply);

      /// Changes the callbacks for a socket
      ///
      /// The sender must be the owner of the socket.
      ///
      /// Can be called inside `PSIBASE_SUBJECTIVE_TX`
      ///
      /// `err` of a request or of a websocket handshake is called with
      /// `(socket, optional<HttpReply>)` and must be declared
      /// `method(err, socket, reply, maxDynamicData(0xffffffff))`; `err` of
      /// an established websocket is called with `(socket)` and is declared
      /// without a cap.
      void setCallback(std::int32_t          socket,
                       psibase::MethodNumber callback,
                       psibase::MethodNumber err);

      /// Close a socket
      ///
      /// The socket should be either a websocket
      /// or a pending http request. The regular close notification
      /// will be called. A websocket's client is told nothing but that it
      /// closed (code 1000); to say why, see `send`.
      void asyncClose(std::int32_t socket);

      /// Writes a message to the server log
      void log(psibase::LogMessage::Severity severity, std::string msg);

      /// Returns the root host for a given host
      std::string rootHost(psio::pssz_view<std::string> host);

      /// handles requests to the x-http subdomain
      auto serveSys(psibase::HttpRequest request, std::optional<std::int32_t> socket)
          -> std::optional<psibase::HttpReply>;

      /// The reply `request` would get from the chain, for a request that
      /// arrived as a message on the events socket and not as an HTTP
      /// request of its own (gofractally/psibase#2311). Called by x-events.
      /// It is passed on as a forwarded request is: only this service knows
      /// whether the node requires requests to be identified, and says so
      /// to the chain's HTTP service.
      std::optional<psibase::HttpReply> query(psibase::HttpRequest request);

      /// Whether the rule between two apps' hosts refuses the page that
      /// `request` names in its `Origin` the host of `target`, and with
      /// what (gofractally/psibase#3424): the chain's HTTP service's
      /// answer (HttpServer::hostsRefusal), passed on as it comes. Called
      /// by x-events, for what a message on its socket asks of a service,
      /// by the road its queries take.
      std::optional<psibase::HttpReply> hostsRefusal(psibase::HttpRequest   request,
                                                     psibase::AccountNumber target);

      /// Whether this node answers only requests it can bill to somebody
      /// (gofractally/psibase#2285). Called by x-events, whose socket is
      /// not a request the chain's HTTP service sees and has to be held to
      /// the same rule, and by x-proxy, for a chain host routed through it.
      bool identityRequired();

      /// Called by the host at the beginning of a session
      void startSession();

      /// Returns true if the socket is over a secure connection (e.g. https).
      /// The sender must be the current owner of the socket.
      bool isSecure(int32_t socket);
   };
   PSIO_REFLECT(XHttp,
                method(send, socket, data, flags),
                method(sendRequest, request, tls, endpoint),
                method(websocket, request, tls, endpoint),
                method(autoClose, socket, value),
                method(giveSocket, socket, service, local),
                method(takeSocket, socket, local),
                method(sendReply, socket, response),
                method(accept, socket, reply),
                method(setCallback, socket, callback, err),
                method(asyncClose, socket),
                method(log, severity, attr(msg, utf8)),
                method(rootHost, attr(host, utf8)),
                method(serveSys, request, socket),
                method(query, request),
                method(hostsRefusal, request, target),
                method(identityRequired),
                method(startSession),
                method(isSecure, socket))

   PSIBASE_REFLECT_TABLES(XHttp, XHttp::Subjective, XHttp::Session)

   inline psibase::AccountNumber XHttp::getService(const psibase::HttpRequest& req)
   {
      return getService(req.host, psibase::to<XHttp>().rootHost(req.host));
   }
   inline psibase::AccountNumber XHttp::getService(psio::pssz_view<psibase::HttpRequest> req)
   {
      return getService(req.host(), psibase::to<XHttp>().rootHost(req.host()));
   }

}  // namespace LocalService
