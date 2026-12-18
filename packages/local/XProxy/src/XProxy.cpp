#include <services/local/XProxy.hpp>

#include <psibase/WebSocket.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psibase/webServices.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XHttp.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/HttpServerRequest.hpp>
#include <services/system/RTransact.hpp>

using namespace psibase;
using namespace LocalService;
using namespace SystemService;

namespace
{
   struct Query
   {
      std::vector<OriginServerRow> originServers() const
      {
         std::vector<OriginServerRow> result;
         PSIBASE_SUBJECTIVE_TX
         {
            result.clear();
            auto table = XProxy{}.open<OriginServerTable>();
            for (auto row : table.getIndex<0>())
               result.push_back(std::move(row));
         }
         return result;
      }
      PSIO_REFLECT(Query, method(originServers))
   };

   HttpReply makeError(HttpStatus status, std::string_view msg)
   {
      return {
          .status      = status,
          .contentType = "text/html",
          .body        = {msg.begin(), msg.end()},
      };
   }

   std::string joinPath(std::string_view base, std::string_view suffix)
   {
      if (suffix.empty())
         return std::string(base);
      auto result = std::string(base);

      const bool baseEndsWithSlash     = base.ends_with('/');
      const bool suffixStartsWithSlash = suffix.starts_with('/');

      if (baseEndsWithSlash && suffixStartsWithSlash)
         result.pop_back();
      else if (!baseEndsWithSlash && !suffixStartsWithSlash)
         result.push_back('/');
      result.append(suffix.begin(), suffix.end());

      return result;
   }

   bool pathMatchesBypassPrefix(std::string_view path, const std::vector<std::string>& prefixes)
   {
      for (const auto& prefix : prefixes)
      {
         if (prefix.empty())
            continue;
         if (path.starts_with(prefix))
            return true;
      }
      return false;
   }
}  // namespace

std::optional<HttpReply> XProxy::serveSys(HttpRequest request, std::optional<std::int32_t> socket)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto target = request.path();

   auto subdomain = XHttp::getService(request);

   if (subdomain == getReceiver())
   {
      // Before the check: see adminPreflight
      if (request.method == "OPTIONS")
         return adminPreflight(request, "GET, POST, OPTIONS");

      if (auto reply = to<XAdmin>().checkAuth(request, socket))
         return reply;

      if (auto result = serveGraphQL(request, Query{}))
      {
         for (auto& header : adminCors(request))
            result->headers.push_back(std::move(header));
         return result;
      }

      if (target == "/set_origin_server")
      {
         if (request.method != "POST")
            return HttpReply::methodNotAllowed(request);
         if (request.contentType != "application/json")
         {
            std::string_view msg = "Content-Type must be application/json\n";
            return makeError(HttpStatus::unsupportedMediaType, msg);
         }
         auto table = open<OriginServerTable>();
         auto row   = psio::from_ijson<OriginServerRow>(request.body);

         if (row.host.empty())
         {
            std::string_view msg{"Invalid host for origin server."};
            return makeError(HttpStatus::badRequest, msg);
         }

         if (!row.bypassPrefixes.has_value())
            row.bypassPrefixes = std::vector<std::string>{std::string{"/common"}};

         PSIBASE_SUBJECTIVE_TX
         {
            table.put(row);
         }
         return HttpReply{.headers = allowCors()};
      }

      if (target == "/remove_origin_server")
      {
         if (request.method != "POST")
            return HttpReply::methodNotAllowed(request);
         if (request.contentType != "application/json")
         {
            std::string_view msg = "Content-Type must be application/json\n";
            return makeError(HttpStatus::unsupportedMediaType, msg);
         }
         auto originSubdomain = psio::from_ijson<AccountNumber>(request.body);
         auto table = open<OriginServerTable>();
         PSIBASE_SUBJECTIVE_TX
         {
            if (!table.get(originSubdomain))
            {
               std::string_view msg{"Origin server not found\n"};
               return makeError(HttpStatus::notFound, msg);
            }
            table.erase(originSubdomain);
         }
         return HttpReply{.headers = allowCors()};
      }
   }
   else
   {
      // Try the server registered in HttpServer
      // This allows RPC calls to be handled by the registered server
      if (auto registered = to<HttpServer>().getServer(subdomain))
      {
         // THE CHAIN'S SERVER IS ASKED HERE AS THE CHAIN'S HTTP SERVICE
         // WOULD ASK IT, by the same two readings of the request's
         // headers (HttpServerRequest.hpp), since that service is not on
         // this path:
         //
         //  - what a page of another app's host asks of this host is
         //    refused, with what is let through there let through here
         //    (betweenHosts);
         //  - the account the server is told is the one the session
         //    names, unless a page of another origin asks without a token
         //    of its own: that is nobody (sessionUser).
         if (http_detail::betweenHosts(request, to<XHttp>().rootHost(request.host), subdomain)
                 .refused)
         {
            constexpr std::string_view words = http_detail::betweenHostsRefusal;
            auto                       headers = allowCors();
            headers.push_back({"Cache-Control", "no-store"});
            return HttpReply{.status      = HttpStatus::forbidden,
                             .contentType = "application/json",
                             .body        = std::vector(words.begin(), words.end()),
                             .headers     = std::move(headers)};
         }
         auto session = to<RTransact>().getSession(request);
         auto user    = http_detail::sessionUser(session.user, session.bearer, request);

         // A CHAIN HOST THAT GOES THROUGH HERE IS HELD TO WHETHER VISITORS
         // MUST SIGN IN, as every other is: the chain's HTTP service, which
         // applies that for a request that reaches it, is not on this path
         // (the chain's server is called directly, below). Whether they
         // must is x-http's to say (its one reader of the node's setting).
         // Here it is held strictly: with it on, a request that names no
         // account is refused, a preflight apart (it carries nobody's
         // name). What the chain's HTTP service lets a visitor have with
         // it on (the sign-in page's own files, a signed transaction) is
         // not let through here: a host routed through this service is one
         // an operator put behind it.
         //
         // (Whether a request names an account is read from its session,
         // as before, whoever the server is then told is asking.)
         if (!session.user && request.method != "OPTIONS" && to<XHttp>().identityRequired())
         {
            constexpr std::string_view words = R"({"error":"sign-in required"})";
            return HttpReply{.status      = HttpStatus::unauthorized,
                             .contentType = "application/json",
                             .body        = std::vector(words.begin(), words.end()),
                             .headers     = {{"Cache-Control", "no-store"}}};
         }

         to<XHttp>().giveSocket(*socket, *registered, false);

         // The chain's server for this name is given the request as the
         // chain's http service would give it: the account, and nothing
         // that says who the visitor is (the one list, see
         // stripAuthenticationHeaders), nor a word of where the request
         // came through, which only the node says.
         auto forService = request;
         SystemService::http_detail::stripAuthenticationHeaders(forService);
         SystemService::http_detail::stripViaHeader(forService);
         auto reply = from(HttpServer::service)
                          .to<ServerInterface>(*registered)
                          .serveSys(forService, socket, user);

         if (!to<XHttp>().takeSocket(*socket, false))
            return {};
         if (reply)
            return reply;
      }
   }

   // Try the upstream server
   // A lookup: no section
   auto table        = open<OriginServerTable>();
   auto originServer = table.get(subdomain);
   if (originServer)
   {
      if (originServer->bypassPrefixes &&
          pathMatchesBypassPrefix(request.path(), *originServer->bypassPrefixes))
         return {};

      // The origin server is somebody else's computer. It is sent nothing
      // this network gave the browser or the caller to say who they are:
      // no `__Host-` or `__Secure-` cookie and no Authorization header
      // (on this service's own host that is the administrator's). The
      // site's own cookies go with the request.
      SystemService::http_detail::stripPlatformCredentials(request);

      if (auto originUrl = psibase::splitURL(originServer->host); !originUrl.scheme.empty())
      {
         if (!originUrl.host.empty())
            request.host = originUrl.host;
         request.target = joinPath(originUrl.path, request.target);
      }
      else
      {
         request.host = originServer->host;
      }
      std::int32_t          upstream;
      psibase::MethodNumber callback;
      if (isWebSocketHandshake(request))
      {
         upstream = to<XHttp>().websocket(request, originServer->tls, originServer->endpoint);
         callback = MethodNumber{"onAccept"};
      }
      else
      {
         upstream = to<XHttp>().sendRequest(request, originServer->tls, originServer->endpoint);
         callback = MethodNumber{"onReply"};
      }
      auto requests = open<ProxyTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         to<XHttp>().autoClose(*socket, false);
         to<XHttp>().setCallback(upstream, callback, MethodNumber{"onError"});
         requests.put({upstream, *socket});
      }
   }
   return {};
}

void XProxy::onReply(std::int32_t socket, psibase::HttpReply reply)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto table = open<ProxyTable>();
   // The reply is sent once, after the commit: a send is not undone when the
   // body runs again.
   std::optional<ProxyRow> row;
   PSIBASE_SUBJECTIVE_TX
   {
      row = table.get(socket);
      if (row)
      {
         to<XHttp>().autoClose(row->socket2, true);
         table.remove(*row);
      }
   }
   if (row)
   {
      // The origin server answers on a host of this network: it sets
      // cookies of its own there, for that host only.
      SystemService::http_detail::stripPlatformSetCookies(reply.headers);
      to<XHttp>().sendReply(row->socket2, std::move(reply));
   }
}

void XProxy::onAccept(std::int32_t socket, psibase::HttpReply reply)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto                    table = open<ProxyTable>();
   auto                    ws    = open<WebSocketTable>();
   std::optional<ProxyRow> row;
   PSIBASE_SUBJECTIVE_TX
   {
      row = table.get(socket);
      if (row)
      {
         to<XHttp>().autoClose(row->socket2, true);
         table.remove(*row);
      }
   }
   if (row)
   {
      SystemService::http_detail::stripPlatformSetCookies(reply.headers);
      to<XHttp>().accept(row->socket2, std::move(reply));
      PSIBASE_SUBJECTIVE_TX
      {
         to<XHttp>().setCallback(row->socket1, MethodNumber{"recv"}, MethodNumber{"close"});
         to<XHttp>().setCallback(row->socket2, MethodNumber{"recv"}, MethodNumber{"close"});
         ws.put({row->socket1, row->socket2});
         ws.put({row->socket2, row->socket1});
      }
   }
}

void XProxy::onError(std::int32_t socket, std::optional<psibase::HttpReply> reply)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto table = open<ProxyTable>();
   if (!reply)
   {
      std::string_view msg{"Bad Gateway"};
      reply = makeError(HttpStatus::badGateway, msg);
   }
   // As in onReply: the reply is sent once, after the commit.
   std::optional<ProxyRow> row;
   PSIBASE_SUBJECTIVE_TX
   {
      row = table.get(socket);
      if (row)
      {
         to<XHttp>().autoClose(row->socket2, true);
         table.remove(*row);
      }
   }
   if (row)
   {
      SystemService::http_detail::stripPlatformSetCookies(reply->headers);
      to<XHttp>().sendReply(row->socket2, std::move(*reply));
   }
}

void XProxy::close(std::int32_t socket)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto table = open<WebSocketTable>();
   PSIBASE_SUBJECTIVE_TX
   {
      if (auto row = table.get(socket))
      {
         auto row2 = table.get(row->to);
         check(row2.has_value(),
               "upstream and downstream sockets must be added and removed atomically");
         table.remove(*row);
         table.remove(*row2);
         to<XHttp>().asyncClose(row->to);
      }
   }
}

void XProxy::recv(std::int32_t                        socket,
                  psio::pssz_view<std::vector<char>> data,
                  std::uint32_t                       flags)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto table = open<WebSocketTable>();
   auto row   = table.get(socket);
   if (row)
      to<XHttp>().send(row->to, data, flags);
}

PSIBASE_DISPATCH(XProxy)
