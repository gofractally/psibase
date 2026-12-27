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
      // THE TOKEN THE SOCKET IS HELD TO (gofractally/psibase#3381) is
      // `token`: the one of its last `token` message that the node took.
      // What is kept of it, from the look that took it, so that the
      // socket's sign-in ends when that token ends:
      // - what the token is retired under (r-transact, BoundSession).
      //   Empty: the socket holds no token, or one that cannot be given up;
      std::string tokenId;
      // - the second the token expires in (as far as 32 bits reach);
      std::uint32_t until = 0;
      // - the first block in which a move of the account's sign-in
      //   number ends the socket: the block after the one the token was
      //   looked at in. It stands for the number the socket was bound
      //   under, which is the number as that look found it.
      std::uint32_t from = 0;
      using ByToken      = psibase::CompositeKey<&EventSocket::tokenId, &EventSocket::socket>;
      PSIO_REFLECT(EventSocket, socket, user, token, host, filters, guest, tokenId, until, from)
   };
   using EventSocketTable =
       psibase::Table<EventSocket, &EventSocket::socket, EventSocket::ByToken{}>;
   PSIO_REFLECT_TYPENAME(EventSocketTable)

   /// WHO A SOCKET IS, AND WHAT BECOMES OF A TOKEN: THE WHOLE RULE.
   ///
   /// 1. A socket opens as nobody. Nothing of the request that opens it
   ///    says who it is (see XEvents, below).
   /// 2. A message whose `token` is EMPTY makes the socket nobody (signed
   ///    out). It is never refused.
   /// 3. A message whose `token` the node TAKES (a session, an account's
   ///    or a guest's) makes that the socket's standing identity: the
   ///    socket keeps the token, and what it asks from then on is read as
   ///    the token's account (a guest's: as nobody, by somebody the node
   ///    knows), until its next `token` message.
   /// 4. A message whose `token` the node DOES NOT TAKE is refused whole.
   ///    Nothing of it is applied: the socket keeps whom it was signed in
   ///    as and what it was subscribed to, an `unsubscribe` or `subscribe`
   ///    in the message is not done, and no subscription is made for its
   ///    query. Then:
   ///    - if the message carries a `query`, the query is answered in the
   ///      ordinary answer frame (`QueryResult`): under the query's own
   ///      `sub`, with the head block as any answer has, the status
   ///      `tokenNotTakenStatus` and the body `tokenNotTakenReason`. The
   ///      socket stays open. One socket serves every app of a page and
   ///      each app's own token comes with that app's query: one app's
   ///      ended token does not close the others' feed;
   ///    - if it carries no query, the socket is closed, with the close
   ///      frame's code `tokenNotTakenCode` and reason
   ///      `tokenNotTakenReason`. One code of this service's own, so that
   ///      a client can tell this close from every other.
   /// 5. A message WITHOUT a token that carries a `subscribe` or a `query`,
   ///    on a socket that keeps a token: THE KEPT TOKEN IS LOOKED AT AGAIN
   ///    before anything of the message is applied. A sign-in can end
   ///    while its socket is open (gofractally/psibase#2817: the account's
   ///    keys change, the token is given up, or it expires). A kept token
   ///    that is no session any more closes the socket as in 4
   ///    (`tokenNotTakenCode`, `tokenNotTakenReason`), and nothing of the
   ///    message is applied. (A socket that holds a filter is as a rule
   ///    closed before it gets this far: 8.)
   /// 6. A message without a token that carries an `unsubscribe` and
   ///    neither of those is applied, with no look at the kept token.
   /// 7. WHAT THE SOCKET HAD, WHERE A TOKEN CHANGES WHO IT IS. A filter
   ///    reads as the account the socket was when the filter was made.
   ///    - A message that brings a `token` (2 or 3) and NOTHING ELSE (no
   ///      `unsubscribe`, no `subscribe` and no `query`), and after which
   ///      the socket is somebody else than before (another account, a
   ///      guest in place of an account or of nobody, or nobody), DROPS
   ///      EVERY FILTER THE SOCKET HAS. Nothing is said on the socket for
   ///      it. This is the client whose user changed: what it was sent as
   ///      the last user ends there, whatever it asks next.
   ///    - A token that comes WITH a `subscribe` or a `query` drops
   ///      nothing. It says whom that message's own filters read as, and
   ///      what the earlier messages asked for goes on, each filter as
   ///      the account it was made under. This is the socket that serves
   ///      every app of a page, each app's messages with that app's own
   ///      token.
   ///    - A token that comes WITH an `unsubscribe` and neither of those
   ///      removes what the message names and drops nothing more: that
   ///      socket's other apps keep what they asked for.
   ///    - A token that comes alone and leaves the socket who it was (the
   ///      token it has, or another of the same account) drops nothing.
   ///
   /// The word is the one a request is told the same thing with
   /// (`WWW-Authenticate: Bearer error="invalid_token"`), and the client
   /// signs in again.
   ///
   /// Where the socket is closed nothing else is said on it first. What
   /// comes before the token is looked at stays before it and closes the
   /// socket as it did: a message that is not this record, and a query
   /// over the sizes above.
   ///
   /// 8. A SOCKET'S SIGN-IN ENDS WHEN ITS TOKEN ENDS
   ///    (gofractally/psibase#3381). The socket is held to ONE token: the
   ///    one of its last `token` message that the node took (3). A token
   ///    the node refuses (4) leaves it in place, and the token the
   ///    socket has, said again, changes nothing. When that token ends
   ///    while the socket is open the node closes the socket as in 4
   ///    (`tokenNotTakenCode`, `tokenNotTakenReason`), and does not wait
   ///    for the socket to ask something:
   ///    - GIVEN UP (`POST /logout`, from anywhere): r-transact, which
   ///      retires the token, tells this service (`tokenRetired`), and
   ///      every socket held to that token is closed, with or without a
   ///      filter;
   ///    - THE ACCOUNT'S SIGN-IN NUMBER MOVED (its keys were replaced, it
   ///      was paused or frozen, its auth service was set): the accounts
   ///      service says so in a UI event (`AuthSeqMoved`). This service
   ///      is not run when an event is delivered, so it gives the node,
   ///      with the socket's filters, the end of the socket's sign-in
   ///      (XEvents.cpp, `given`), and the node closes the socket when
   ///      the block that carries the event is the head, before anything
   ///      of that block is sent to it;
   ///    - EXPIRED: the bound is kept with the socket when the token is
   ///      taken. The node closes a socket past it when it next has
   ///      something to send it, and does not send it; and at the
   ///      socket's next subscribe or query (5) the bound is enough.
   ///    Nothing is looked up for the last two, nothing is done per
   ///    event, and no timer runs. A close speaks of the token the socket
   ///    is held to at that moment: a socket that was given a renewed
   ///    token (alone, of the same account: 7) is held to the renewed
   ///    one from then on.
   ///
   /// WHAT 8 DOES NOT REACH.
   /// - A filter made under ANOTHER token than the socket's last: the
   ///   socket of a page of many apps, each app's messages with that
   ///   app's own token (7). Such a filter reads as the account it was
   ///   made under, and goes on after ITS token has ended for as long as
   ///   the socket's own token is a session and no token comes alone and
   ///   makes the socket somebody else (7). A socket that was made nobody
   ///   WITH a subscribe (the empty token, 2) holds no token at all and
   ///   keeps the filters it had.
   /// - A socket without a filter, where the number moves or the token
   ///   expires: it is sent nothing, and 5 closes it when it next asks.
   /// - A block the node's event hub never saw (dropped under load, or
   ///   of a fork it did not follow): the sockets are told to read again
   ///   (`EventsReset`), and 5 closes the one that then asks.
   /// - A node of the C++ program, until its hub follows
   ///   (doc/consensus/cpp-follows.md): there only a token that is given
   ///   up closes its sockets.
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
      /// put a header on a WebSocket, so this is the first message. Sent
      /// WITH a query or a subscribe, it leaves what the socket already
      /// subscribed to as it is, each filter as the account it was made
      /// under: being signed in is per app, and one socket serves every
      /// app, so the token is sent with the next app's query whenever
      /// that app's user is a different one. Sent WITH an unsubscribe,
      /// the message removes what it names and nothing more. Sent ALONE,
      /// with no other member, where it makes the socket somebody else,
      /// it drops what the socket had subscribed to: the client's user
      /// changed. An empty token: nobody (signed out). A token that does
      /// not check out refuses the whole message: its query is answered
      /// `tokenNotTakenStatus`, and a message without a query closes the
      /// socket (`tokenNotTakenCode`). The whole rule is above
      /// (`tokenNotTakenCode`).
      std::optional<std::string> token;
      /// Services to stop receiving events of
      std::optional<std::vector<psibase::AccountNumber>> unsubscribe;
      /// Services to receive events of, in addition to those already asked
      /// for. Naming a service again replaces what was asked of it. There
      /// may be many of these messages over the life of a socket, one as
      /// each app's query is made. If the token the socket keeps is no
      /// longer a session nothing is subscribed to: the socket is closed
      /// (`tokenNotTakenCode`).
      std::optional<std::vector<EventFilterRequest>> subscribe;
      /// A query, and with it the subscription to what changes its answer.
      /// It replaces what the socket had subscribed to of that service.
      /// If the token the socket keeps is no longer a session the query is
      /// not answered: the socket is closed (`tokenNotTakenCode`). If the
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
      /// A token was given up (gofractally/psibase#3381): every socket
      /// that is held to it is closed, `tokenNotTakenCode` and
      /// `tokenNotTakenReason`. `id` is what the token was retired under.
      /// Called by r-transact, which retires tokens, and by nobody else.
      void tokenRetired(std::string id);
   };
   PSIO_REFLECT(XEvents,
                method(serveSys, request, socket),
                method(recv, socket, data, flags),
                method(close, socket),
                method(tokenRetired, id))
   PSIBASE_REFLECT_TABLES(XEvents, XEvents::Session)
}  // namespace LocalService
