#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/UiEvent.hpp>

namespace LocalService
{
   // A WebSocket that may subscribe to UI events, and who it is signed in
   // as (the empty account: nobody).
   struct EventSocket
   {
      std::int32_t           socket;
      psibase::AccountNumber user;
      PSIO_REFLECT(EventSocket, socket, user)
   };
   using EventSocketTable = psibase::Table<EventSocket, &EventSocket::socket>;
   PSIO_REFLECT_TYPENAME(EventSocketTable)

   /// What a client sends to say which events it wants. It replaces what
   /// the socket asked for before; an empty list ends the subscription.
   /// A filter that names only the service asks for every event of it.
   struct EventFilterRequest
   {
      psibase::AccountNumber service;
      /// Which of the service's events, one bit each (the low 56 bits).
      /// Absent: all of them.
      std::optional<std::uint64_t> mask;
      /// Which kinds, one bit each: 1 UI events, 2 history events. Absent:
      /// every kind.
      std::optional<std::uint8_t> kinds;
      PSIO_REFLECT(EventFilterRequest, service, mask, kinds)
   };
   struct EventSubscribeRequest
   {
      std::vector<EventFilterRequest> filters;
      PSIO_REFLECT(EventSubscribeRequest, filters)
   };

   /// Live UI events (gofractally/psibase#2311).
   ///
   /// `GET /subscribe` on this service's subdomain upgrades to a WebSocket.
   /// The account is the one the request is signed in as, if any; it is
   /// decided here, once, and cannot be changed by the client. The client
   /// then sends a text message, an EventSubscribeRequest as JSON:
   ///
   ///     {"filters": [{"service": "tokens", "mask": 3, "kinds": 2}]}
   ///
   /// From then on the node itself writes to the socket: the public events
   /// of those services and the ones whose audience names the account. The
   /// messages are binary and described in psibase/UiEvent.hpp. This
   /// service runs once per connection and once per change of
   /// subscription, never per event.
   ///
   /// On a node that keeps no UI events (psinode --ui-events off) the
   /// socket is closed when it asks for a subscription.
   struct XEvents : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-events"};
      using Session                 = psibase::SessionTables<EventSocketTable>;

      auto serveSys(const psibase::HttpRequest& request, std::optional<std::int32_t> socket)
          -> std::optional<psibase::HttpReply>;
      void recv(std::int32_t socket, psio::pssz_view<std::vector<char>> data, std::uint32_t flags);
      void close(std::int32_t socket);
   };
   PSIO_REFLECT(XEvents,
                method(serveSys, request, socket),
                method(recv, socket, data, flags),
                method(close, socket))
   PSIBASE_REFLECT_TABLES(XEvents, XEvents::Session)
}  // namespace LocalService
