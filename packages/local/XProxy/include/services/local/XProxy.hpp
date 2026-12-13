#pragma once

#include <cstdint>
#include <optional>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/SocketInfo.hpp>
#include <psibase/Table.hpp>
#include <string>
#include <vector>

namespace LocalService
{
   /// A subdomain of the node that is answered by another server (the
   /// "origin server"), set by the node's administrator.
   ///
   /// WHAT THE ORIGIN SERVER IS AND IS NOT SENT. It is somebody else's
   /// computer answering on a host of this network, so it is sent nothing
   /// this network gave the browser or the caller to say who they are:
   /// every cookie named `__Host-...` or `__Secure-...` (in any case of
   /// the prefix) and the `Authorization` header are removed from the
   /// request. Every other cookie and header goes with it. In the other
   /// direction, a `Set-Cookie` of the origin server's that names a
   /// `__Host-...` or `__Secure-...` cookie is not passed to the browser,
   /// and the `Domain` attribute is taken off the others: what the site
   /// sets is for the proxied host alone.
   ///
   /// So a site behind this must not name its own cookies with those
   /// prefixes (it will neither get them back nor see them set), cannot
   /// set a cookie for more than the one host, and is never told who the
   /// visitor is on this network.
   struct OriginServerRow
   {
      psibase::AccountNumber                  subdomain;
      std::string                             host;
      std::optional<psibase::TLSInfo>         tls;
      std::optional<psibase::SocketEndpoint>  endpoint;
      std::optional<std::vector<std::string>> bypassPrefixes;
      PSIO_REFLECT(OriginServerRow, subdomain, host, tls, endpoint, bypassPrefixes)
   };
   using OriginServerTable = psibase::Table<OriginServerRow, &OriginServerRow::subdomain>;
   PSIO_REFLECT_TYPENAME(OriginServerTable)

   struct ProxyRow
   {
      std::int32_t socket1;
      std::int32_t socket2;
      PSIO_REFLECT(ProxyRow, socket1, socket2)
   };
   using ProxyTable = psibase::Table<ProxyRow, &ProxyRow::socket1>;
   PSIO_REFLECT_TYPENAME(ProxyTable)

   struct WebSocketRow
   {
      std::int32_t from;
      std::int32_t to;
      PSIO_REFLECT(WebSocketRow, from, to)
   };
   using WebSocketTable = psibase::Table<WebSocketRow, &WebSocketRow::from, &WebSocketRow::to>;
   PSIO_REFLECT_TYPENAME(WebSocketTable)

   struct XProxy : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-proxy"};
      using Subjective              = psibase::SubjectiveTables<OriginServerTable>;
      using Session                 = psibase::SessionTables<ProxyTable, WebSocketTable>;

      auto serveSys(psibase::HttpRequest        request,
                    std::optional<std::int32_t> socket) -> std::optional<psibase::HttpReply>;
      void onReply(std::int32_t socket, psibase::HttpReply reply);
      void onAccept(std::int32_t socket, psibase::HttpReply reply);
      void onError(std::int32_t socket, std::optional<psibase::HttpReply> reply);
      void recv(std::int32_t socket, psio::pssz_view<std::vector<char>> data, std::uint32_t flags);
      void close(std::int32_t socket);
   };
   PSIO_REFLECT(XProxy,
                method(serveSys, request, socket),
                method(onReply, socket, reply),
                method(onAccept, socket, reply),
                // An HTTP reply has no size limit: the 4-byte class, at its top. With the cap
                // stated, (socket) under the same cap is this call without a reply.
                method(onError, socket, reply, maxDynamicData(0xffffffff)),
                method(recv, socket, data, flags),
                method(close, socket))
   PSIBASE_REFLECT_TABLES(XProxy, XProxy::Subjective, XProxy::Session)
}  // namespace LocalService
