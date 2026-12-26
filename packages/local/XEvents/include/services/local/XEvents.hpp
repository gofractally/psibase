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

   /// A query sent on the socket. It is answered with `result` (see
   /// psibase/UiEvent.hpp) and starts a subscription to the service's
   /// events, read as the account the socket is signed in as, from the
   /// block after the one the answer was read at.
   /// The most bytes the target and the body of a query on the socket may
   /// have. A query over either closes the socket.
   inline constexpr std::size_t maxQueryTarget = 2048;
   inline constexpr std::size_t maxQueryBody   = 64 * 1024;

   struct EventQueryRequest
   {
      /// The client's number for the subscription. The answer and every
      /// event sent for it carry it.
      std::uint32_t sub = 0;
      /// The service asked, and whose events are subscribed to
      psibase::AccountNumber service;
      /// The request, as it would be made to the service's host
      std::string                target = "/graphql";
      std::optional<std::string> method;       // POST if there is a body, GET otherwise
      std::optional<std::string> contentType;  // application/graphql by default
      std::optional<std::string> body;
      /// Which of the service's events, as in a subscribe filter
      std::optional<std::uint64_t> mask;
      std::optional<std::uint8_t>  kinds;
      PSIO_REFLECT(EventQueryRequest, sub, service, target, method, contentType, body, mask, kinds)
   };

   // A WebSocket that may subscribe to events: who what it asks next is
   // read as (the empty account: nobody) and what it has asked for so far.
   struct EventSocket
   {
      std::int32_t           socket;
      psibase::AccountNumber user;
      // The token `user` came from: a query is made with it
      std::string token;
      // The host the connection was made to: a token is checked as a
      // request to this host would be.
      std::string host;
      // One entry per service
      std::vector<psibase::UiEventFilter> filters;
      // Signed in with a passkey and no account (a guest): reads as nobody,
      // but is somebody the node knows, which matters on a node that
      // answers only whom it can bill.
      bool guest = false;
      PSIO_REFLECT(EventSocket, socket, user, token, host, filters, guest)
   };
   using EventSocketTable = psibase::Table<EventSocket, &EventSocket::socket>;
   PSIO_REFLECT_TYPENAME(EventSocketTable)

   /// HOW A SOCKET IS TOLD THAT THE NODE DOES NOT TAKE A TOKEN. The word
   /// is the one a request is told the same thing with (`WWW-Authenticate:
   /// Bearer error="invalid_token"`), and the client signs in again.
   ///
   /// A MESSAGE WHOSE `token` IS NO SESSION IS REFUSED WHOLE. Nothing of it
   /// is applied: the socket keeps whom it was signed in as and what it
   /// was subscribed to, an `unsubscribe` or `subscribe` in the message is
   /// not done, and no subscription is made for its query. Then:
   /// - if the message carries a `query`, the query is answered in the
   ///   ordinary answer frame (`QueryResult`): under the query's own
   ///   `sub`, with the head block as any answer has, the status
   ///   `tokenNotTakenStatus` and the body `tokenNotTakenReason`. The
   ///   socket stays open. One socket serves every app of a page and each
   ///   app's own token comes with that app's query: one app's ended
   ///   token does not close the others' feed;
   /// - if it carries no query, the socket is closed, with the close
   ///   frame's code `tokenNotTakenCode` and reason `tokenNotTakenReason`.
   ///   One code of this service's own, so that a client can tell this
   ///   close from every other.
   ///
   /// A QUERY WITHOUT A TOKEN, on a socket whose own token was a session
   /// and no longer is (gofractally/psibase#2817), closes the socket in
   /// the same way: the socket's token is looked at again each time the
   /// socket asks a query.
   ///
   /// Where the socket is closed nothing else is said on it first. What
   /// comes before the token is looked at stays before it and closes the
   /// socket as it did: a message that is not this record, and a query
   /// over the sizes above.
   inline constexpr std::uint16_t    tokenNotTakenCode   = 4401;
   inline constexpr std::string_view tokenNotTakenReason = "invalid_token";
   inline constexpr std::uint16_t    tokenNotTakenStatus = 401;

   /// A message from the client: binary, this record packed (pssz), with
   /// one or more of the members. They are applied in the order listed
   /// here. Both ends have the types and nothing on this socket is JSON:
   /// a text message, or bytes that are not this record, close the socket.
   struct EventSocketRequest
   {
      /// Who the queries and subscriptions that FOLLOW are read as: the
      /// token a query carries as `Authorization: Bearer`. A browser cannot
      /// put a header on a WebSocket, so this is the first message. What
      /// the socket already subscribed to keeps the account it was made
      /// under: being signed in is per app, and one socket serves every
      /// app, so the token is sent again whenever the next app's user is a
      /// different one. An empty token: nobody (signed out). A token that
      /// does not check out refuses the whole message: its query is
      /// answered `tokenNotTakenStatus`, and a message without a query
      /// closes the socket (`tokenNotTakenCode`).
      std::optional<std::string> token;
      /// Services to stop receiving events of
      std::optional<std::vector<psibase::AccountNumber>> unsubscribe;
      /// Services to receive events of, in addition to those already asked
      /// for. Naming a service again replaces what was asked of it. There
      /// may be many of these messages over the life of a socket, one as
      /// each app's query is made.
      std::optional<std::vector<EventFilterRequest>> subscribe;
      /// A query, and with it the subscription to what changes its answer.
      /// It replaces what the socket had subscribed to of that service.
      /// If the socket's token is no longer a session the query is not
      /// answered: the socket is closed (`tokenNotTakenCode`). If the
      /// message brings a token of its own that is no session, the query
      /// is answered `tokenNotTakenStatus` and starts no subscription.
      std::optional<EventQueryRequest> query;
      PSIO_REFLECT(EventSocketRequest, token, unsubscribe, subscribe, query)
   };

   /// Live events (gofractally/psibase#2311).
   ///
   /// `GET /subscribe` on this service's subdomain upgrades to a WebSocket.
   /// It is the supervisor's socket: one per browser, for every app.
   ///
   /// Each message from the client is a packed EventSocketRequest. Shown
   /// here as their members:
   ///
   ///     {token: "..."}                                     first: who is asking
   ///     {query: {sub: 17, service: tokens, body: "{ balances { ... } }"}}
   ///     {query: {sub: 18, service: nft, body: "..."}}
   ///     {unsubscribe: [tokens]}
   ///
   /// A query is answered on the socket with its block, and from the block
   /// after that the service's events follow under the query's `sub`: the
   /// query and its subscription are one request, so nothing is missed
   /// between them and nothing is sent twice. (`subscribe` remains for a
   /// client that wants events without a query.)
   ///
   /// From then on the node itself writes to the socket: for each service
   /// subscribed to, its public events and the ones whose audience names
   /// the account the socket is signed in as. After each message from the
   /// client that leaves the socket subscribed to something, the node sends
   /// `subscribed` with the block after which the events of what it is now
   /// subscribed to follow (for a service added by that message, that is
   /// where its events begin). The messages are packed EventSocketMessage
   /// and described in psibase/UiEvent.hpp. This service runs once per
   /// connection and once per message from the client, never per event.
   ///
   /// WHO A SOCKET IS comes from its `token` messages and from nothing
   /// else. Nothing of the request that opens the socket is read for it:
   /// not this host's session cookie, an account's or a guest's, which a
   /// browser sends with a socket that a page of any host of the network
   /// opens (gofractally/psibase#3386), and not a token in the
   /// Authorization header. So a socket that reads as somebody holds that
   /// somebody's token. A socket that has sent no token reads as nobody:
   /// public events only. That is what an app's page gets if it opens one
   /// itself, since a page has no token.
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
