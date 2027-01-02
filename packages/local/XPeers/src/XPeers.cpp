#include <services/local/XPeers.hpp>

#include <psibase/WebSocket.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/serveGraphQL.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XDb.hpp>
#include <services/local/XHttp.hpp>
#include <services/local/XTimer.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/HttpServerRequest.hpp>
#include <services/system/RTransact.hpp>

using namespace psibase;
using namespace LocalService;
using namespace SystemService;

namespace
{
   struct ConnectRequest
   {
      std::string url;
      PSIO_REFLECT(ConnectRequest, url)
   };

   struct ConnectReply
   {
      std::int32_t id;
      std::string  endpoint;
      PSIO_REFLECT(ConnectReply, id, endpoint)
   };

   struct DisconnectRequest
   {
      std::int32_t id;
      PSIO_REFLECT(DisconnectRequest, id)
   };

   struct UserRequest
   {
      AccountNumber account;
      bool          accept = true;
      PSIO_REFLECT(UserRequest, account, accept)
   };

   struct AuthorizationRequest
   {
      std::string                url;
      std::optional<std::string> token;
      PSIO_REFLECT(AuthorizationRequest, url, token)
   };

   std::vector<HttpHeader> allowCorsCredentials(const HttpRequest& req, AccountNumber account)
   {
      auto result = allowCors(req, account);
      // Nothing is allowed to an origin that is not named: no header at all
      // then, as before the admin page's routes were opened to it.
      if (result.empty())
         return result;
      result.push_back({"Access-Control-Allow-Credentials", "true"});
      for (auto& h : result)
      {
         if (h.matches("Access-Control-Allow-Headers"))
         {
            h.value = "Content-Type, Authorization";
            break;
         }
      }
      return result;
   }

   HttpReply error(HttpStatus status, std::string_view msg)
   {
      return HttpReply{.status = status, .contentType = "text/html", .body{msg.begin(), msg.end()}};
   }

   bool chainIsBooted()
   {
      auto mode   = KvMode::read;
      auto prefix = std::span<const char>();
      auto native = Native::Tables{to<XDb>().open(DbId::native, prefix, mode), mode};
      auto row    = native.open<StatusTable>().get({});
      return row && row->head;
   }

   constexpr MicroSeconds timeoutBase  = std::chrono::seconds(30);
   constexpr MicroSeconds timeoutDelta = std::chrono::seconds(30);
   constexpr MicroSeconds timeoutMax   = std::chrono::seconds(300);

   void addUrl(const std::string& url)
   {
      auto urls      = XPeers{}.open<UrlTable>();
      auto urlTimers = XPeers{}.open<UrlTimerTable>();
      auto row       = urls.get(url);
      if (!row)
      {
         auto now = std::chrono::time_point_cast<MicroSeconds>(std::chrono::steady_clock::now());
         row      = {url, 0, false, timeoutBase, now + timeoutBase, std::nullopt};
      }
      if (row->timerId)
      {
         to<XTimer>().cancel(*row->timerId);
         urlTimers.erase(*row->timerId);
         row->timerId.reset();
      }
      ++row->refcount;
      check(row->refcount != 0, "Integer overflow");
      urls.put(*row);
   }

   bool removeUrl(UrlTable& urls, UrlTimerTable& urlTimers, const std::string& url)
   {
      auto row = urls.get(url).value();
      check(!row.timerId, "Timer should not be running when the url is connected");
      if (--row.refcount == 0)
      {
         if (!row.autoconnect)
         {
            urls.remove(row);
         }
         else
         {
            auto now = std::chrono::time_point_cast<MicroSeconds>(std::chrono::steady_clock::now());
            if (now < row.retryTime)
            {
               auto id = to<XTimer>().runAt(row.retryTime, MethodNumber{"onTimer"});
               urlTimers.put({id, url});
               row.timerId = id;
               urls.put(row);
            }
            else
            {
               row.currentTimeout = timeoutBase;
               row.retryTime      = now + row.currentTimeout;
               urls.put(row);
               return true;
            }
         }
      }
      else
      {
         urls.put(row);
      }
      return false;
   }

   std::vector<std::string> removeUrls(const std::vector<std::string>& urls)
   {
      auto                     table  = XPeers{}.open<UrlTable>();
      auto                     timers = XPeers{}.open<UrlTimerTable>();
      std::vector<std::string> result;
      PSIBASE_SUBJECTIVE_TX
      {
         result.clear();
         for (const auto& url : urls)
         {
            if (removeUrl(table, timers, url))
               result.push_back(url);
         }
      }
      return result;
   }

   std::int32_t connect(std::string                 peer,
                        std::optional<std::int32_t> requestSocket   = std::nullopt,
                        const HttpRequest*          originalRequest = nullptr)
   {
      if (peer.find('/') == std::string::npos)
         peer = "http://" + peer;
      std::optional<TLSInfo>        tls;
      std::optional<SocketEndpoint> endpoint;
      auto                          url = splitURL(peer);
      HttpRequest                   request{
          .method = "GET",
          .target = "/p2p",
      };
      std::vector<std::string> hosts;
      bool                     secure = false;
      bool                     local  = false;
      if (url.scheme == "https" || url.scheme == "wss")
      {
         secure = true;
         tls.emplace();
         request.host = "x-peers." + std::string{url.host};
         hosts.push_back(std::string{url.domain()});
      }
      else if (url.scheme == "http" || url.scheme == "ws")
      {
         request.host = "x-peers." + std::string{url.host};
         hosts.push_back(std::string{url.domain()});
      }
      else
      {
         local        = true;
         request.host = "x-peers.psibase.localhost";
         endpoint     = LocalEndpoint{peer};
      }
      auto                      authTable = XPeers{}.open<UrlAuthTable>();
      std::optional<UrlAuthRow> auth;
      PSIBASE_SUBJECTIVE_TX
      {
         auth = authTable.get(peer);
      }
      // Outside the body: the header is added once however often it runs
      if (auth)
      {
         request.headers.push_back({"Authorization", "Bearer " + auth->token});
      }
      std::int32_t socket = to<XHttp>().websocket(request, std::move(tls), std::move(endpoint));

      auto peers = XPeers{}.open<PeerConnectionTable>();
      auto urls  = XPeers{}.open<UrlTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         to<XHttp>().setCallback(socket, MethodNumber{"onP2P"}, MethodNumber{"errP2P"});
         if (requestSocket)
         {
            auto connectionRequests = XPeers{}.open<ConnectionRequestTable>();
            check(originalRequest != nullptr, "request is required if requestSocket is provided");
            connectionRequests.put(
                {socket, *requestSocket, allowCorsCredentials(*originalRequest, XAdmin::service)});
            to<XHttp>().autoClose(*requestSocket, false);
         }

         // hosts and peer are copied, not moved: the body may run again
         peers.put({.socket     = socket,
                    .peerSocket = -1,
                    .nodeId     = 0,
                    .urls       = std::vector{peer},
                    .hosts      = hosts,
                    .secure     = secure,
                    .local      = local,
                    .outgoing   = true});
         addUrl(peer);
      }
      return socket;
   }

   std::uint64_t myNodeId()
   {
      auto          table = XPeers{}.open<NodeIdTable>();
      std::uint64_t result;
      PSIBASE_SUBJECTIVE_TX
      {
         if (auto row = table.get({}))
         {
            result = row->nodeId;
         }
         else
         {
            psibase::raw::getRandom(&result, sizeof(result));
            table.put({result});
         }
      }
      return result;
   }

   struct IdMessage
   {
      static const std::uint8_t type = 64;
      std::uint64_t             nodeId;
      std::int32_t              connectionId;
      PSIO_REFLECT(IdMessage, nodeId, connectionId)
   };
   struct DuplicateConnectionMessage
   {
      static const std::uint8_t type = 65;
      std::int32_t              connectionId;
      bool                      secure;
      PSIO_REFLECT(DuplicateConnectionMessage, connectionId, secure)
   };
   struct HostnamesMessage
   {
      static const std::uint8_t type = 66;
      std::vector<std::string>  hosts;
      PSIO_REFLECT(HostnamesMessage, hosts)
   };
   struct CheckDuplicatesMessage
   {
      static const std::uint8_t type = 67;
      PSIO_REFLECT(CheckDuplicatesMessage)
   };

   template <typename T>
   std::vector<char> serializeMessage(const T& msg)
   {
      // The type of the message, then its PSSZ
      std::vector<char> result;
      result.push_back(T::type);
      psio::to_pssz(msg, result);
      return result;
   }

   template <typename T>
   T deserializeMessage(std::span<const char> msg)
   {
      return psio::from_pssz<T>(msg.subspan(1));
   }

   bool hasCommonHost(const PeerConnection& lhs, const PeerConnection& rhs)
   {
      for (const auto& lhost : lhs.hosts)
      {
         for (const auto& rhost : rhs.hosts)
         {
            if (lhost == rhost)
               return true;
         }
      }
      return false;
   }

   void getDuplicates(PeerConnectionTable&  peers,
                      HostIdTable&          hostIds,
                      const PeerConnection& row,
                      auto&                 result)
   {
      if (row.outgoing)
      {
         // TODO: find other outgoing connections with the same set of hosts
         for (const auto& host : row.hosts)
         {
            for (const auto& duplicate :
                 hostIds.getIndex<0>().subindex(std::tuple(false, host, row.nodeId)))
            {
               result.push_back(
                   {duplicate.socket, DuplicateConnectionMessage{row.peerSocket, row.secure}});
            }
         }
      }
      else
      {
         for (const auto& host : row.hosts)
         {
            for (const auto& duplicate :
                 hostIds.getIndex<0>().subindex(std::tuple(true, host, row.nodeId)))
            {
               auto out = peers.get(duplicate.socket).value();
               result.push_back(
                   {row.socket, DuplicateConnectionMessage{out.peerSocket, out.secure}});
            }
         }
      }
   }

   void updateHosts(HostIdTable& hostIds, PeerConnection& row, std::vector<std::string>&& hosts)
   {
      for (const auto& host : row.hosts)
      {
         hostIds.remove({row.outgoing, host, row.nodeId, row.socket});
      }
      row.hosts = std::move(hosts);
      for (const auto& host : row.hosts)
      {
         hostIds.put({row.outgoing, host, row.nodeId, row.socket});
      }
   }

   void removePeer(std::int32_t socket)
   {
      auto table   = XPeers{}.open<PeerConnectionTable>();
      auto hostIds = XPeers{}.open<HostIdTable>();
      auto urls    = XPeers{}.open<UrlTable>();

      std::vector<std::string> reconnectNow;
      PSIBASE_SUBJECTIVE_TX
      {
         auto row = table.get(socket).value();
         updateHosts(hostIds, row, {});
         table.remove(row);
         reconnectNow = removeUrls(row.urls);
      }
      for (auto& url : reconnectNow)
      {
         connect(url);
      }
   }

   void recvMessage(std::int32_t socket, IdMessage&& msg)
   {
      printf("Id %s\n", psio::to_ijson(msg).c_str());
      auto table   = XPeers{}.open<PeerConnectionTable>();
      auto hostIds = XPeers{}.open<HostIdTable>();
      std::vector<std::pair<std::int32_t, DuplicateConnectionMessage>> messages;
      PSIBASE_SUBJECTIVE_TX
      {
         messages.clear();
         auto row       = table.get(socket).value();
         row.peerSocket = msg.connectionId;
         row.nodeId     = msg.nodeId;
         table.put(row);
         if (row.fixedHosts())
         {
            for (const auto& host : row.hosts)
            {
               hostIds.put({row.outgoing, host, row.nodeId, socket});
            }
            getDuplicates(table, hostIds, row, messages);
         }
      }
      for (auto&& [peer, msg] : messages)
      {
         to<XHttp>().send(peer, serializeMessage(msg), WebSocketFlags::binary);
      }
   }

   void recvMessage(std::int32_t socket, HostnamesMessage&& msg)
   {
      printf("Hostnames %s\n", psio::to_ijson(msg).c_str());
      auto table   = XPeers{}.open<PeerConnectionTable>();
      auto hostIds = XPeers{}.open<HostIdTable>();
      std::vector<std::pair<std::int32_t, DuplicateConnectionMessage>> messages;
      bool                                                             outgoing;
      PSIBASE_SUBJECTIVE_TX
      {
         messages.clear();
         auto row = table.get(socket).value();
         if (!row.fixedHosts())
         {
            // A copy, not a move: the body may run again
            updateHosts(hostIds, row, std::vector<std::string>{msg.hosts});
            table.put(row);
            getDuplicates(table, hostIds, row, messages);
         }
         outgoing = row.outgoing;
      }
      for (auto&& [peer, msg] : messages)
      {
         to<XHttp>().send(peer, serializeMessage(msg), WebSocketFlags::binary);
      }
      if (!outgoing)
         to<XHttp>().send(socket, serializeMessage(CheckDuplicatesMessage{}),
                          WebSocketFlags::binary);
   }
   // After we receive this on an outgoing connection, we know that
   // the peer has received our hostnames, so sending a DuplicateConnectionMessage
   // on a different socket will work correctly.
   void recvMessage(std::int32_t socket, CheckDuplicatesMessage&& msg)
   {
      printf("CheckDuplicates %s\n", psio::to_ijson(msg).c_str());
      auto table   = XPeers{}.open<PeerConnectionTable>();
      auto hostIds = XPeers{}.open<HostIdTable>();
      std::vector<std::pair<std::int32_t, DuplicateConnectionMessage>> messages;
      PSIBASE_SUBJECTIVE_TX
      {
         messages.clear();
         auto row = table.get(socket).value();
         getDuplicates(table, hostIds, row, messages);
      }
      for (auto&& [peer, msg] : messages)
      {
         to<XHttp>().send(peer, serializeMessage(msg), WebSocketFlags::binary);
      }
   }
   void recvMessage(std::int32_t socket, DuplicateConnectionMessage&& msg)
   {
      printf("DuplicateConnection %s\n", psio::to_ijson(msg).c_str());
      auto table = XPeers{}.open<PeerConnectionTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         auto out = table.get(socket);
         auto in  = table.get(msg.connectionId);
         if (in && out && out->outgoing)
         {
            if (in->nodeId == out->nodeId && hasCommonHost(*in, *out))
            {
               if (msg.secure && !out->secure ||
                   msg.secure == out->secure && out->nodeId < myNodeId())
               {
                  for (auto& url : out->urls)
                  {
                     if (!std::ranges::contains(in->urls, url))
                     {
                        addUrl(url);
                        in->urls.push_back(std::move(url));
                     }
                  }
                  out->urls.clear();
                  table.put(*in);
                  to<XHttp>().asyncClose(socket);
               }
            }
         }
      }
   }

   std::optional<HttpReply> checkP2PAuth(const HttpRequest& req)
   {
      std::optional<AccountNumber> user;
      if (chainIsBooted())
      {
         // A peer is a node and sends a token. A cookie that a browser adds
         // to a socket another host's page opens is nobody's
         // (nodeSessionUser: the rule of every host of the node's own).
         auto session = to<RTransact>().getSession(req);
         user         = http_detail::nodeSessionUser(session.user, session.bearer, req);
      }
      bool listed;
      bool anybody;
      PSIBASE_SUBJECTIVE_TX
      {
         listed  = user && XPeers{}.open<PeerUsernameTable>().get(*user).has_value();
         anybody = to<XAdmin>().options().p2p;
      }
      // SAFETY: asked as each link is made: the list lets in no account
      // that its owner froze.
      if (anybody || (listed && !frozenByItsOwner(*user)))
         return {};
      return error(user ? HttpStatus::forbidden : HttpStatus::unauthorized, "Not authorized");
   }

   struct GQLPeerConnection
   {
      std::int32_t             id;
      std::vector<std::string> urls;
      std::vector<std::string> hosts;
      std::string              endpoint() const
      {
         auto table = Native::session(KvMode::read).open<SocketTable>();
         auto row   = table.get(id);
         check(row.has_value(), "Missing SocketRow for PeerConnection");
         return std::visit(
             [](auto& info)
             {
                if constexpr (requires { info.endpoint; })
                {
                   if (info.endpoint)
                      return to_string(*info.endpoint);
                }
                return std::string();
             },
             row->info);
      }
      PSIO_REFLECT(GQLPeerConnection, id, urls, hosts, method(endpoint))
   };

   struct GQLUrl
   {
      std::string url;
      // Working state for connected(); not a field of the query result.
      std::uint32_t refcount;
      bool          hasToken() const { return XPeers{}.open<UrlAuthTable>().get(url).has_value(); }
      bool          connected() const { return refcount != 0; }
      PSIO_REFLECT(GQLUrl, url, method(hasToken), method(connected))
   };

   struct Query
   {
      auto peers(psio::graphql::key_range<std::int32_t> range, psio::graphql::page_args page) const
      {
         return psio::graphql::paginate(
             psio::graphql::transform(
                 IndexView{XPeers{}.open<PeerConnectionTable>().getIndex<0>()},
                 [](psio::shared_pssz<PeerConnection> packed)
                 {
                    auto row = packed.unpack();
                    return GQLPeerConnection{std::move(row.socket), std::move(row.urls),
                                             std::move(row.hosts)};
                 }),
             range, page, allRows);
      }
      auto urls(psio::graphql::key_range<std::string> range, psio::graphql::page_args page) const
      {
         return psio::graphql::paginate(
             psio::graphql::transform(IndexView{XPeers{}.open<UrlTable>().getIndex<0>()},
                                      [](psio::shared_pssz<UrlRow> packed)
                                      {
                                         auto row = packed.unpack();
                                         return GQLUrl{std::move(row.url), std::move(row.refcount)};
                                      }),
             range, page, allRows);
      }
      auto users() const { return XPeers{}.open<PeerUsernameTable>().getIndex<0>(); }
      PSIO_REFLECT(Query, method(peers, range, page), method(urls, range, page), method(users))
   };

}  // namespace

auto XPeers::serveSys(const HttpRequest& request, std::optional<std::int32_t> socket)
    -> std::optional<HttpReply>
{
   check(getSender() == XHttp::service, "Wrong sender");

   auto target = request.path();
   if (target == "/p2p")
   {
      // A request that is no socket's handshake opens nothing. It is told
      // so before anything is asked about who sent it: checkP2PAuth reads
      // the request's session, and none is read for a request like that.
      auto reply = webSocketHandshake(request);
      if (!reply)
      {
         std::string_view msg{"/p2p is a websocket endpoint"};
         return HttpReply{.status      = HttpStatus::upgradeRequired,
                          .contentType = "text/html",
                          .body{msg.begin(), msg.end()},
                          .headers = {{"Upgrade", "websocket"}}};
      }

      if (auto refused = checkP2PAuth(request))
         return refused;

      if (auto origin = request.getHeader("origin"))
      {
         if (allowCorsSubdomains(request).empty())
         {
            std::string_view msg{"Cross-origin request refused"};
            return HttpReply{.status      = HttpStatus::badRequest,
                             .contentType = "text/html",
                             .body{msg.begin(), msg.end()}};
         }
      }
      to<XHttp>().accept(*socket, *reply);
      auto table = Native::session().open<SocketTable>();
      auto peers = open<PeerConnectionTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         auto  row     = table.get(*socket).value();
         auto& oldInfo = std::get<WebSocketInfo>(row.info);
         row.info      = P2PSocketInfo{std::move(oldInfo.endpoint), std::move(oldInfo.tls)};
         table.put(row);
         peers.put({.socket     = *socket,
                    .peerSocket = -1,
                    .nodeId     = 0,
                    .secure     = false,
                    .local      = false,
                    .outgoing   = false});
         to<XHttp>().setCallback(*socket, MethodNumber{"recvP2P"}, MethodNumber{"closeP2P"});
      }
      auto options = to<XAdmin>().options();
      to<XHttp>().send(*socket, serializeMessage(IdMessage{myNodeId(), *socket}),
                       WebSocketFlags::binary);
      to<XHttp>().send(*socket, serializeMessage(HostnamesMessage{std::move(options.hosts)}),
                       WebSocketFlags::binary);
      return {};
   }

   if (request.method == "OPTIONS")
   {
      HttpReply result{.headers = allowCorsCredentials(request, XAdmin::service)};
      result.headers.push_back({"Allow", "GET, POST, PUT, OPTIONS, DELETE"});
      return result;
   }

   if (auto reply = to<XAdmin>().checkAuth(request, socket))
      return reply;

   if (target == "/connect")
   {
      if (request.contentType != "application/json")
      {
         std::string_view msg{"Content-Type must be application/json"};
         return HttpReply{.status      = HttpStatus::unsupportedMediaType,
                          .contentType = "text/html",
                          .body{msg.begin(), msg.end()}};
      }
      if (request.method != "POST")
         return HttpReply::methodNotAllowed(request);
      auto body = psio::from_ijson<ConnectRequest>(request.body);
      connect(body.url, socket, &request);

      return {};
   }
   else if (target == "/disconnect")
   {
      if (request.contentType != "application/json")
      {
         std::string_view msg{"Content-Type must be application/json"};
         return HttpReply{.status      = HttpStatus::unsupportedMediaType,
                          .contentType = "text/html",
                          .body{msg.begin(), msg.end()}};
      }
      if (request.method != "POST")
         return HttpReply::methodNotAllowed(request);

      auto body = psio::from_ijson<DisconnectRequest>(request.body);

      auto                          table = XPeers{}.open<PeerConnectionTable>();
      std::optional<PeerConnection> row;
      PSIBASE_SUBJECTIVE_TX
      {
         row = table.get(body.id);
         if (row)
         {
            to<XHttp>().asyncClose(row->socket);
         }
      }
      if (row)
      {
         return HttpReply{.headers = allowCorsCredentials(request, XAdmin::service)};
      }
      else
      {
         std::string_view msg{"Socket not found"};
         return HttpReply{.status      = HttpStatus::notFound,
                          .contentType = "text/html",
                          .body{msg.begin(), msg.end()},
                          .headers = allowCorsCredentials(request, XAdmin::service)};
      }
   }
   else if (target == "/users")
   {
      if (request.contentType != "application/json")
         return error(HttpStatus::unsupportedMediaType, "Content-Type must be application/json");
      if (request.method != "POST")
         return HttpReply::methodNotAllowed(request);

      auto body = psio::from_ijson<UserRequest>(request.body);

      auto table = open<PeerUsernameTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         if (body.accept)
         {
            table.put({body.account});
         }
         else
         {
            table.erase(body.account);
         }
      }
      return HttpReply{.headers = allowCorsCredentials(request, XAdmin::service)};
   }
   else if (target == "/authorization")
   {
      if (request.contentType != "application/json")
         return error(HttpStatus::unsupportedMediaType, "Content-Type must be application/json");
      if (request.method != "POST")
         return HttpReply::methodNotAllowed(request);

      auto body = psio::from_ijson<AuthorizationRequest>(request.body);

      auto table = open<UrlAuthTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         if (body.token)
         {
            table.put({body.url, *body.token});
         }
         else
         {
            table.erase(body.url);
         }
      }
      return HttpReply{.headers = allowCorsCredentials(request, XAdmin::service)};
   }
   else if (target == "/peers")
   {
      std::vector<PeerConnection> result;
      auto                        peers = open<PeerConnectionTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         result.clear();
         for (auto row : peers.getIndex<0>())
         {
            result.push_back(std::move(row));
         }
      }
      // Read by the admin page, from its own host
      HttpReply reply{.status      = HttpStatus::ok,
                      .contentType = "application/json",
                      .headers     = allowCorsCredentials(request, XAdmin::service)};
      psio::to_ijson(result, reply.body);
      return reply;
   }
   else if (target == "/urls")
   {
      std::vector<UrlRow> result;
      auto                urls = open<UrlTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         result.clear();
         for (auto row : urls.getIndex<0>())
         {
            result.push_back(std::move(row));
         }
      }
      // Read by the admin page, from its own host
      HttpReply reply{.status      = HttpStatus::ok,
                      .contentType = "application/json",
                      .headers     = allowCorsCredentials(request, XAdmin::service)};
      psio::to_ijson(result, reply.body);
      return reply;
   }
   else if (target == "/graphql")
   {
      PSIBASE_SUBJECTIVE_TX
      {
         auto result = serveGraphQL(request, Query{});
         if (result)
            result->headers = allowCorsCredentials(request, XAdmin::service);
         return result;
      }
   }
   return {};
}

void XPeers::onConfig()
{
   check(getSender() == XAdmin::service, "Wrong sender");
   auto                     opts      = open<AdminOptionsTable>();
   auto                     urls      = open<UrlTable>();
   auto                     urlTimers = open<UrlTimerTable>();
   std::vector<std::string> newConnections;
   PSIBASE_SUBJECTIVE_TX
   {
      newConnections.clear();
      auto options    = to<XAdmin>().options();
      auto oldOptions = opts.get({}).value_or(AdminOptionsRow{});
      // Unset autoconnect for urls that are no longer in peers
      for (const auto& peer : oldOptions.peers)
      {
         if (!std::ranges::contains(options.peers, peer))
         {
            auto url = urls.get(peer);
            check(url && url->autoconnect, "Url in peers should have autoconnect set");
            if (url->refcount == 0)
            {
               // The timer might not be running, because there's a window
               // between the timer's expiration and when the new connection
               // is started.
               if (url->timerId)
               {
                  to<XTimer>().cancel(*url->timerId);
                  urlTimers.erase(*url->timerId);
                  url->timerId.reset();
               }
               urls.remove(*url);
            }
            else
            {
               url->autoconnect = false;
               urls.put(*url);
            }
         }
      }
      for (const auto& peer : options.peers)
      {
         auto url = urls.get(peer);
         if (!url)
         {
            auto now = std::chrono::time_point_cast<MicroSeconds>(std::chrono::steady_clock::now());
            url      = {peer, 0, false, timeoutBase, now + timeoutBase, std::nullopt};
         }
         if (!url->autoconnect)
         {
            url->autoconnect = true;
            urls.put(*url);
            if (url->refcount == 0)
               newConnections.push_back(peer);
         }
      }
      opts.put(options);
   }
   for (auto& url : newConnections)
   {
      connect(url);
   }
}

void XPeers::onP2P(std::int32_t socket, HttpReply reply)
{
   check(getSender() == XHttp::service, "Wrong sender");
   std::optional<ConnectionRequestRow> request;
   std::optional<ConnectReply>         replyBody;
   auto                                connectionRequests = open<ConnectionRequestTable>();
   PSIBASE_SUBJECTIVE_TX
   {
      auto table = Native::session().open<SocketTable>();
      auto row   = table.get(socket);
      check(row.has_value(), "Missing socket row");
      auto& oldInfo = std::get<WebSocketInfo>(row->info);
      request       = connectionRequests.get(socket);
      if (request)
      {
         connectionRequests.remove(*request);
         to<XHttp>().autoClose(request->requestSocket, true);
         replyBody = {socket, oldInfo.endpoint ? to_string(*oldInfo.endpoint) : ""};
      }
      bool secure = oldInfo.tls.has_value();
      bool local  = oldInfo.endpoint && std::holds_alternative<LocalEndpoint>(*oldInfo.endpoint);
      row->info   = P2PSocketInfo{std::move(oldInfo.endpoint), std::move(oldInfo.tls)};
      table.put(*row);
      to<XHttp>().setCallback(socket, MethodNumber{"recvP2P"}, MethodNumber{"closeP2P"});
   }
   if (request)
   {
      HttpReply reply{
          .status      = HttpStatus::ok,
          .contentType = "application/json",
          .headers     = std::move(request->replyHeaders),
      };
      psio::to_ijson(*replyBody, reply.body);
      to<XHttp>().sendReply(request->requestSocket, std::move(reply));
   }
   to<XHttp>().send(socket, serializeMessage(IdMessage{myNodeId(), socket}),
                    WebSocketFlags::binary);
   to<XHttp>().send(socket, serializeMessage(HostnamesMessage{to<XAdmin>().options().hosts}),
                    WebSocketFlags::binary);
}

void XPeers::errP2P(std::int32_t socket, std::optional<HttpReply> reply)
{
   check(getSender() == XHttp::service, "Wrong sender");
   std::optional<ConnectionRequestRow> request;
   auto                                connectionRequests = open<ConnectionRequestTable>();
   auto                                peers              = open<PeerConnectionTable>();
   auto                                urls               = open<UrlTable>();
   std::vector<std::string>            reconnectNow;
   PSIBASE_SUBJECTIVE_TX
   {
      request = connectionRequests.get(socket);
      if (request)
      {
         connectionRequests.remove(*request);
         to<XHttp>().autoClose(request->requestSocket, true);
      }
      auto conn = peers.get(socket);
      check(conn.has_value(), "Missing PeerConnection");
      peers.remove(*conn);
      reconnectNow = removeUrls(conn->urls);
   }
   if (request)
   {
      std::string_view msg{"Could not open p2p connection"};
      to<XHttp>().sendReply(request->requestSocket,
                            HttpReply{.status      = HttpStatus::badRequest,
                                      .contentType = "text/html",
                                      .body{msg.begin(), msg.end()},
                                      .headers = std::move(request->replyHeaders)});
   }
   for (auto& url : reconnectNow)
   {
      connect(std::move(url));
   }
}

void XPeers::recvP2P(std::int32_t                        socket,
                     psio::pssz_view<std::vector<char>> data,
                     std::uint32_t                       flags)
{
   check(getSender() == XHttp::service, "Wrong sender");
   check(!data.empty(), "Invalid message");
   switch (data[0].unpack())
   {
      case IdMessage::type:
         return recvMessage(socket, deserializeMessage<IdMessage>(data));
      case HostnamesMessage::type:
         return recvMessage(socket, deserializeMessage<HostnamesMessage>(data));
      case CheckDuplicatesMessage::type:
         return recvMessage(socket, deserializeMessage<CheckDuplicatesMessage>(data));
      case DuplicateConnectionMessage::type:
         return recvMessage(socket, deserializeMessage<DuplicateConnectionMessage>(data));
      default:
         abortMessage(std::format("Unknown message type: {}", static_cast<int>(data[0])));
   }
}

void XPeers::closeP2P(std::int32_t socket)
{
   check(getSender() == XHttp::service, "Wrong sender");
   removePeer(socket);
}

void XPeers::onTimer(std::uint64_t timerId)
{
   check(getSender() == XTimer::service, "Wrong sender");
   auto                  timers = open<UrlTimerTable>();
   auto                  urls   = open<UrlTable>();
   std::optional<UrlRow> url;
   PSIBASE_SUBJECTIVE_TX
   {
      if (auto row = timers.get(timerId))
      {
         timers.remove(*row);
         url = urls.get(row->url);
         check(url && url->timerId == timerId,
               "Invariant failure: UrlTimerRow should be removed when it is cancelled");
         check(url->autoconnect && url->refcount == 0,
               "url timer should be cancelled, when not reconnecting");
         url->currentTimeout = std::min(url->currentTimeout + timeoutDelta, timeoutMax);
         url->retryTime += url->currentTimeout;
         url->timerId.reset();
         urls.put(*url);
      }
   }
   if (url)
      connect(url->url);
}

PSIBASE_DISPATCH(XPeers)
