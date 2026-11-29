#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/UiEvent.hpp>

namespace LocalService
{
   // What a filter asks for of one service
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

   // A WebSocket that may subscribe to events: who it is signed in as (the
   // empty account: nobody) and what it has asked for so far.
   struct EventSocket
   {
      std::int32_t           socket;
      psibase::AccountNumber user;
      // The host the connection was made to: a token is checked as a
      // request to this host would be.
      std::string host;
      // One entry per service
      std::vector<psibase::UiEventFilter> filters;
      PSIO_REFLECT(EventSocket, socket, user, host, filters)
   };
   using EventSocketTable = psibase::Table<EventSocket, &EventSocket::socket>;
   PSIO_REFLECT_TYPENAME(EventSocketTable)

   /// A message from the client: text, JSON, one or more of the members.
   /// They are applied in the order listed here.
   struct EventSocketRequest
   {
      /// Signs the socket in: the token a query carries as
      /// `Authorization: Bearer`. A browser cannot put a header on a
      /// WebSocket, so this is the first message. It replaces whoever the
      /// socket was signed in as and ends everything it had subscribed to:
      /// what follows is read as the new account. A token that does not
      /// check out closes the socket.
      std::optional<std::string> token;
      /// Services to stop receiving events of
      std::optional<std::vector<psibase::AccountNumber>> unsubscribe;
      /// Services to receive events of, in addition to those already asked
      /// for. Naming a service again replaces what was asked of it. There
      /// may be many of these messages over the life of a socket, one as
      /// each app's query is made.
      std::optional<std::vector<EventFilterRequest>> subscribe;
      PSIO_REFLECT(EventSocketRequest, token, unsubscribe, subscribe)
   };

   /// Live events (gofractally/psibase#2311).
   ///
   /// `GET /subscribe` on this service's subdomain upgrades to a WebSocket.
   /// It is the supervisor's socket: one per browser, for every app.
   ///
   ///     {"token": "..."}                                   first: who is asking
   ///     {"subscribe": [{"service": "tokens"}]}             as each app's query is made
   ///     {"subscribe": [{"service": "chainmail", "kinds": 1, "mask": 3}]}
   ///     {"unsubscribe": ["tokens"]}
   ///
   /// From then on the node itself writes to the socket: for each service
   /// subscribed to, its public events and the ones whose audience names
   /// the account the socket is signed in as. After each message from the
   /// client that leaves the socket subscribed to something, the node sends
   /// `subscribed` with the block after which the events of what it is now
   /// subscribed to follow (for a service added by that message, that is
   /// where its events begin). The messages are binary
   /// and described in psibase/UiEvent.hpp. This service runs once per
   /// connection and once per message from the client, never per event.
   ///
   /// A socket that sends no token (and was not opened with a credential
   /// in the request) reads as nobody: public events only. That is what an
   /// app's page gets if it opens one itself, since a page has no token.
   /// What an app may read of the user's services is decided by the
   /// supervisor, which owns the signed-in socket.
   ///
   /// On a node that keeps no events (psinode --ui-events off) the socket
   /// is closed when it asks for a subscription.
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
