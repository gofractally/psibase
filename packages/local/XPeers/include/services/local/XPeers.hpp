#pragma once

#include <optional>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <services/local/XAdmin.hpp>

namespace LocalService
{
   struct NodeIdRow
   {
      std::uint64_t nodeId;
      PSIO_REFLECT(NodeIdRow, nodeId);
   };
   using NodeIdTable = psibase::Table<NodeIdRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(NodeIdTable)

   struct ConnectionRequestRow
   {
      std::int32_t                     peerSocket;
      std::int32_t                     requestSocket;
      std::vector<psibase::HttpHeader> replyHeaders;
      PSIO_REFLECT(ConnectionRequestRow, peerSocket, requestSocket, replyHeaders)
   };
   using ConnectionRequestTable =
       psibase::Table<ConnectionRequestRow, &ConnectionRequestRow::peerSocket>;
   PSIO_REFLECT_TYPENAME(ConnectionRequestTable)

   struct PeerConnection
   {
      std::int32_t             socket;
      std::int32_t             peerSocket;
      std::uint64_t            nodeId;
      std::vector<std::string> urls;
      std::vector<std::string> hosts;
      bool                     secure;
      bool                     local;
      bool                     outgoing;

      // Returns true if hosts are determined at connection time
      // and unchangable, false if the hosts are loaded from a
      // hostnamesMessage
      bool fixedHosts() const { return outgoing && !local; }
      PSIO_REFLECT(PeerConnection, socket, peerSocket, nodeId, urls, hosts, secure, local, outgoing)
   };
   using PeerConnectionTable =
       psibase::Table<PeerConnection,
                      &PeerConnection::socket,
                      psibase::CompositeKey<&PeerConnection::outgoing, &PeerConnection::socket>{}>;
   PSIO_REFLECT_TYPENAME(PeerConnectionTable)

   // Accept p2p connections from these users, but from none its owner froze
   struct PeerUsernameRow
   {
      psibase::AccountNumber name;
      PSIO_REFLECT(PeerUsernameRow, name)
   };
   using PeerUsernameTable = psibase::Table<PeerUsernameRow, &PeerUsernameRow::name>;
   PSIO_REFLECT_TYPENAME(PeerUsernameTable)

   struct UrlAuthRow
   {
      std::string url;
      std::string token;
      PSIO_REFLECT(UrlAuthRow, url, token)
   };
   using UrlAuthTable = psibase::Table<UrlAuthRow, &UrlAuthRow::url>;
   PSIO_REFLECT_TYPENAME(UrlAuthTable)

   struct UrlRow
   {
      std::string   url;
      std::uint32_t refcount;
      bool          autoconnect;
      // Increased whenever the connection times out. Reset to the
      // base value when retryTime is reached without the connection
      // failing.
      psibase::MicroSeconds currentTimeout;
      // The earliest time that a connection will be retried
      psibase::MonotonicTimePointUSec retryTime;
      std::optional<std::uint64_t>    timerId;
      PSIO_REFLECT(UrlRow, url, refcount, autoconnect, currentTimeout, retryTime, timerId)
   };
   using UrlTable = psibase::Table<UrlRow, &UrlRow::url>;
   PSIO_REFLECT_TYPENAME(UrlTable)

   struct UrlTimerRow
   {
      std::uint64_t timerId;
      std::string   url;
      PSIO_REFLECT(UrlTimerRow, timerId, url)
   };
   using UrlTimerTable = psibase::Table<UrlTimerRow, &UrlTimerRow::timerId>;
   PSIO_REFLECT_TYPENAME(UrlTimerTable)

   struct HostIdRow
   {
      bool          outgoing;
      std::string   host;
      std::uint64_t nodeId;
      std::int32_t  socket;
      PSIO_REFLECT(HostIdRow, outgoing, host, nodeId, socket)
   };
   using HostIdTable = psibase::Table<HostIdRow,
                                      psibase::CompositeKey<&HostIdRow::outgoing,
                                                            &HostIdRow::host,
                                                            &HostIdRow::nodeId,
                                                            &HostIdRow::socket>{}>;
   PSIO_REFLECT_TYPENAME(HostIdTable)

   struct ChannelPolicy
   {
      std::vector<psibase::AccountNumber> services;
      PSIO_REFLECT(ChannelPolicy, services)
   };
   using ChannelPolicyTable = psibase::Table<ChannelPolicy, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(ChannelPolicyTable)

   struct ChannelLink
   {
      std::int32_t                        socket;
      std::uint64_t                       handle;
      std::vector<psibase::AccountNumber> services;
      std::uint32_t                       received  = 0;
      std::uint32_t                       messages  = 0;
      std::uint64_t                       rx        = 0;
      std::uint64_t                       tx        = 0;
      std::uint64_t                       dropped   = 0;
      std::uint64_t                       window    = 0;
      std::uint32_t                       sent      = 0;
      std::uint32_t                       frames    = 0;
      std::uint64_t                       txDropped = 0;
      PSIO_REFLECT(ChannelLink,
                   socket,
                   handle,
                   services,
                   received,
                   messages,
                   rx,
                   tx,
                   dropped,
                   window,
                   sent,
                   frames,
                   txDropped)
   };
   using ChannelLinks = psibase::Table<ChannelLink, &ChannelLink::socket>;
   PSIO_REFLECT_TYPENAME(ChannelLinks)

   struct PeerPacket
   {
      std::uint64_t     peer;
      std::vector<char> data;
      PSIO_REFLECT(PeerPacket, peer, data)
   };
   struct ChannelQueue
   {
      psibase::AccountNumber  service;
      std::uint32_t           bytes = 0;
      std::vector<PeerPacket> packets;
      PSIO_REFLECT(ChannelQueue, service, bytes, packets)
   };
   using ChannelQueueTable = psibase::Table<ChannelQueue, &ChannelQueue::service>;
   PSIO_REFLECT_TYPENAME(ChannelQueueTable)

   struct ChannelClock
   {
      std::uint64_t                   id;
      psibase::AccountNumber          service;
      psibase::MonotonicTimePointUSec at;
      PSIO_REFLECT(ChannelClock, id, service, at)
   };
   using ChannelClockTable =
       psibase::Table<ChannelClock, &ChannelClock::service, &ChannelClock::id>;
   PSIO_REFLECT_TYPENAME(ChannelClockTable)

   struct XPeers : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-peers"};
      using Subjective =
          psibase::SubjectiveTables<PeerUsernameTable, UrlAuthTable, ChannelPolicyTable>;
      using Session = psibase::SessionTables<NodeIdTable,
                                             ConnectionRequestTable,
                                             PeerConnectionTable,
                                             HostIdTable,
                                             UrlTable,
                                             UrlTimerTable,
                                             AdminOptionsTable,
                                             ChannelLinks,
                                             ChannelQueueTable,
                                             ChannelClockTable>;
      auto serveSys(const psibase::HttpRequest& request, std::optional<std::int32_t> socket)
          -> std::optional<psibase::HttpReply>;

      // Called by XAdmin to handle config changes (host names/peers)
      void onConfig();

      // Internal callbacks
      void onP2P(std::int32_t socket, psibase::HttpReply reply);
      void errP2P(std::int32_t socket, std::optional<psibase::HttpReply> reply);
      void recvP2P(std::int32_t                       socket,
                   psio::pssz_view<std::vector<char>> data,
                   std::uint32_t                      flags);
      void closeP2P(std::int32_t socket);
      void wake(std::uint32_t delayMs);
      void onTimer(std::uint64_t timerId);
   };
   PSIO_REFLECT(XPeers,
                method(serveSys, request, socket),
                method(onConfig),
                method(onP2P, socket, reply),
                // An HTTP reply has no size limit: the 4-byte class, at its top. With the cap
                // stated, (socket) under the same cap is this call without a reply.
                method(errP2P, socket, reply, maxDynamicData(0xffffffff)),
                method(recvP2P, socket, data, flags),
                method(closeP2P, socket),
                method(wake, delayMs),
                method(onTimer, timerId))
   PSIBASE_REFLECT_TABLES(XPeers, XPeers::Subjective, XPeers::Session)
}  // namespace LocalService
