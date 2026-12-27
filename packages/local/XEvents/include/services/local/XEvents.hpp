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
      // THE PAGE THAT OPENED THE SOCKET (gofractally/psibase#3424): the
      // Origin header of the opening request as it came, which a browser
      // writes and a page cannot. Empty: the request named none (a client
      // that is no browser). What a message on the socket asks of a
      // service, by a query or by a subscribe, is asked by that page, and
      // is held to the rule between two apps' hosts by this.
      std::string origin;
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
      PSIO_REFLECT(EventSocket,
                   socket,
                   user,
                   token,
                   host,
                   origin,
                   filters,
                   guest,
                   tokenId,
                   until,
                   from)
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
   ///    knows), until its next `token` message. What the socket asked
   ///    BEFORE goes by what else the message carries, in two forms (7).
   ///    A token that comes WITH a `query`, a `subscribe` or an
   ///    `unsubscribe` and makes a socket that was nobody an account
   ///    leaves what the socket asked as nobody. A token that comes ALONE
   ///    and makes the socket somebody else leaves nothing of what the
   ///    socket had, what it asked as nobody included.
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
   /// 7. WHAT THE SOCKET HAD, WHERE A TOKEN CHANGES WHO IT IS. A FILTER
   ///    LIVES ONLY AS LONG AS THE SOCKET IS THE ACCOUNT THAT MADE IT
   ///    (gofractally/psibase#3381). A filter reads as the account the
   ///    socket was when the filter was made.
   ///    - A message after which the socket is not the account it was (it
   ///      brings the empty token, 2, or a token of another account or a
   ///      guest's, 3) DROPS EVERY FILTER MADE AS THAT ACCOUNT, whatever
   ///      else the message carries: a `query`, a `subscribe`, an
   ///      `unsubscribe` (one that names nothing too), or nothing. Nothing
   ///      is said on the socket for it. What the message itself asks is
   ///      then applied, as whom its token said. So no socket reads as an
   ///      account whose token it does not hold.
   ///    - What a socket asked as NOBODY (or as a guest) reads what is
   ///      public, and stays where a token that comes WITH a `query`, a
   ///      `subscribe` or an `unsubscribe` makes the socket an account.
   ///      This is the socket that serves every app of a page: it opens
   ///      as nobody or as a guest and asks for the event of every block,
   ///      and then sends each app's query with the person's token for
   ///      that app. Those tokens are of one account.
   ///    - A message that brings a `token` and NOTHING ELSE (no
   ///      `unsubscribe`, no `subscribe` and no `query`), and after which
   ///      the socket is somebody else than before (another account, a
   ///      guest in place of an account or of nobody, or nobody), DROPS
   ///      EVERY FILTER THE SOCKET HAS, what it asked as nobody too. This
   ///      is the client whose user changed: what it was sent as the last
   ///      user ends there, whatever it asks next.
   ///    - A token of the SAME account (the token the socket has, or
   ///      another of that account: a renewed one), alone or with
   ///      something, drops nothing but what the message's own
   ///      `unsubscribe` names. The socket is held to it from then on (8).
   ///    - On a node that answers only the identified, a socket that is
   ///      nobody keeps no filter at all: a guest's, of the blocks, goes
   ///      where the guest is made nobody.
   ///
   /// The word is the one a request is told the same thing with
   /// (`WWW-Authenticate: Bearer error="invalid_token"`), and the client
   /// signs in again.
   ///
   /// Where the socket is closed nothing else is said on it first. What
   /// comes before the token is looked at stays before it and closes the
   /// socket as it did: a message that is not this record, and a query
   /// over the sizes above. One more refusal comes before the token is
   /// looked at, in the shape of 4 and under a code of its own: of a
   /// message that asks a service the page that opened the socket may
   /// not ask (`betweenHostsCode`, below).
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
   ///      the block that carries the event is the head. Of that block
   ///      the socket is sent nothing more from the transaction that
   ///      moves the number on, whatever it says meanwhile (what the
   ///      block's earlier transactions said went out as they were
   ///      applied);
   ///    - EXPIRED: the bound is kept with the socket when the token is
   ///      taken. The node closes a socket past it when it next has
   ///      something to send it, and does not send it; and at the
   ///      socket's next subscribe or query (5) the bound is enough.
   ///    Nothing is looked up for the last two, nothing is done per
   ///    event, and no timer runs. A close speaks of the token the socket
   ///    is held to at that moment: a socket that was given a renewed
   ///    token (of the same account: 7) is held to the renewed one from
   ///    then on. A token that makes the socket ANOTHER account is the
   ///    one it is held to as well, and what it leaves of the socket's
   ///    filters has the two forms of 7. With a `query`, a `subscribe` or
   ///    an `unsubscribe` in the message, only what the socket asked as
   ///    nobody stays. Alone, nothing stays, not what the socket asked as
   ///    nobody either.
   ///
   ///    WHERE THE CHAIN GOES ON FROM ANOTHER BRANCH, a socket whose
   ///    token was looked at in a block of the branch that is left (the
   ///    end it was given begins above the first block of the branch that
   ///    is taken) is closed by the node with an ORDINARY close, the code
   ///    1012 and the reason "branch switched", not `tokenNotTakenCode`:
   ///    what that look found is not true of the chain any more, and
   ///    nothing says that the token has ended. The client connects
   ///    again, and its token is looked at against the chain as it now
   ///    is. A socket bound at or below that block stays, and is held to
   ///    the blocks of the branch that is taken.
   ///
   /// WHAT 8 DOES NOT REACH.
   /// - A filter made under ANOTHER TOKEN OF THE SAME ACCOUNT than the
   ///   socket's last: the socket of a page of many apps, each app's
   ///   messages with the person's token for that app (7). When THAT
   ///   token is given up or expires the filter goes on, for as long as
   ///   the socket's own token is a session: the socket is that
   ///   account's still, by a sign-in that has not ended. A move of the
   ///   account's number ends them all. (A filter made as another
   ///   account is not kept at all: 7.)
   /// - A socket that is nobody holds no token and has no end. It has
   ///   only what it asked as nobody or as a guest: what is public.
   /// - A socket without a filter, where the number moves or the token
   ///   expires: it is sent nothing, and 5 closes it when it next asks.
   /// - What the node's event hub did not see: a block that was dropped
   ///   under load, and the blocks of a branch the node ran earlier and
   ///   goes back to (the hub is told the head and no block). Every
   ///   socket is told to read again (`EventsReset`) and NONE IS CLOSED
   ///   for it: a number that moved in what was not seen ends a socket
   ///   only when it next asks (5).
   /// - A node of the C++ program, until its hub follows
   ///   (doc/consensus/cpp-follows.md): there only a token that is given
   ///   up closes its sockets.
   inline constexpr std::uint16_t    tokenNotTakenCode   = 4401;
   inline constexpr std::string_view tokenNotTakenReason = "invalid_token";
   inline constexpr std::uint16_t    tokenNotTakenStatus = 401;

   /// THE CLOSE CODE OF A MESSAGE THAT THE RULE BETWEEN TWO APPS' HOSTS
   /// REFUSES and that carries no query (gofractally/psibase#3424; the
   /// rule is at XEvents, below: "WHAT A PAGE MAY ASK OVER ITS SOCKET").
   /// The close frame's reason is the words a request of that page is
   /// refused with (SystemService::http_detail::betweenHostsRefusal, as
   /// the chain's HTTP service gives them, and no more of them than the
   /// 123 bytes a close frame holds). Not `tokenNotTakenCode`: that one
   /// tells a page to sign in again, and no sign-in changes what a page
   /// may ask.
   inline constexpr std::uint16_t betweenHostsCode = 4403;

   /// A message from the client: binary, this record packed (pssz), with
   /// one or more of the members. They are applied in the order listed
   /// here. Both ends have the types and nothing on this socket is JSON:
   /// a text message, or bytes that are not this record, close the socket.
   struct EventSocketRequest
   {
      /// Who the queries and subscriptions that FOLLOW are read as: the
      /// token a query carries as `Authorization: Bearer`. A browser cannot
      /// put a header on a WebSocket, so this is the first message. A
      /// filter lives only as long as the socket is the account that made
      /// it: a token after which the socket is not the account it was
      /// drops every filter made as that account, whatever else the
      /// message carries. What the socket asked as NOBODY goes by what
      /// else the message carries, in two forms. Sent WITH a query, a
      /// subscribe or an unsubscribe, a token that makes the socket an
      /// account leaves what the socket asked as nobody (one socket
      /// serves every app of a page, and each app's query comes with the
      /// person's token for that app). Sent ALONE, with no other member,
      /// a token that makes the socket somebody else drops everything
      /// the socket had subscribed to, what it asked as nobody too (the
      /// client's user changed). A token of the same account leaves
      /// everything, alone or not. An empty token: nobody (signed out). A
      /// token that does not check out refuses the whole message: its
      /// query is answered `tokenNotTakenStatus`, and a message without a
      /// query closes the socket (`tokenNotTakenCode`). The whole rule is
      /// above (`tokenNotTakenCode`).
      std::optional<std::string> token;
      /// Services to stop receiving events of
      std::optional<std::vector<psibase::AccountNumber>> unsubscribe;
      /// Services to receive events of, in addition to those already asked
      /// for. Naming a service again replaces what was asked of it. There
      /// may be many of these messages over the life of a socket, one as
      /// each app's query is made. If the token the socket keeps is no
      /// longer a session nothing is subscribed to: the socket is closed
      /// (`tokenNotTakenCode`). If the page that opened the socket may
      /// not ask one of the services, nothing is subscribed to either:
      /// the message is refused whole, and without a query the socket is
      /// closed (`betweenHostsCode`).
      std::optional<std::vector<EventFilterRequest>> subscribe;
      /// A query, and with it the subscription to what changes its answer.
      /// It replaces what the socket had subscribed to of that service.
      /// If the token the socket keeps is no longer a session the query is
      /// not answered: the socket is closed (`tokenNotTakenCode`). If the
      /// message brings a token of its own that is no session, the query
      /// is answered `tokenNotTakenStatus` and starts no subscription. If
      /// the page that opened the socket may not ask a service the
      /// message names, the query is answered 403 and starts no
      /// subscription (`betweenHostsCode`).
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
   /// public events only. That is what an app's page gets of its OWN
   /// service if it opens one itself, since a page has no token (of
   /// another app's service it gets nothing: below).
   /// What an app may read of the user's services is decided by the
   /// supervisor, which owns the signed-in socket.
   ///
   /// WHAT A PAGE MAY ASK OVER ITS SOCKET (gofractally/psibase#3424).
   /// What a message asks of a service is asked by the page that opened
   /// the socket, and is held to what that page's own request to the
   /// service's host is held to: the one rule between two apps' hosts
   /// (SystemService::http_detail::betweenHosts). A `query` is a request
   /// to the service it names. A `subscribe`, and the subscription a
   /// query starts, ask for the service's events as the socket's account:
   /// that service's data for the account, which a page of another app's
   /// host is not to have for a token. This service keeps the Origin of
   /// the request that opened the socket, and of the services a message
   /// names in its `query` or in its `subscribe`, one after another up to
   /// the first that is refused, it asks the chain's HTTP service, which
   /// holds the rule (HttpServer::hostsRefusal, by way of x-http). It
   /// reads no rule itself. Which host an Origin names is read at the
   /// handshake as the rule reads it (http_detail::originOfNetwork): a
   /// text that names no host of the network opens no socket, so the
   /// page a socket is kept as is one the rule holds.
   ///
   /// A MESSAGE THAT NAMES A SERVICE THE RULE REFUSES THE PAGE IS REFUSED
   /// WHOLE, in the shape of 4 above (`tokenNotTakenCode`), so that the
   /// socket has one way of refusing a message. Nothing of it is applied:
   /// no filter is made or replaced, an `unsubscribe` in it is not done,
   /// and a `token` in it is not taken (it is not looked at: this
   /// refusal comes before 2 to 7). Then:
   /// - if the message carries a `query`, the query is answered in the
   ///   ordinary answer frame (`QueryResult`), under its own `sub` and
   ///   with the head block: the status 403 and, as the body, the words
   ///   a request of that page is refused with. The socket stays open,
   ///   and what the page asks of its own service on it is answered;
   /// - if it carries no query, the socket is closed, with the close
   ///   frame's code `betweenHostsCode` and those words as its reason.
   /// The refusal does not go by the token: a socket that has said none
   /// is refused the same. It is not read as nobody instead: a page that
   /// gave a token and was sent public events only could not tell.
   ///
   /// What the rule lets through is let through here: the service's own
   /// page, the supervisor's pages and the node's own services' pages
   /// (which act for the person at every app), every page that asks the
   /// supervisor's service, and a socket that names no page at all (a
   /// client that is no browser), for which nothing is asked. An
   /// `unsubscribe` asks nothing of a service and is not held to the
   /// rule. (The chain's HTTP service asks the same rule of the request
   /// a query is answered from, HttpServer::query: a road that answers a
   /// request holds the rule itself, whoever calls it.)
   ///
   /// WHAT FOLLOWS FROM THE RULE, said here and nowhere else:
   /// - AN APP'S OWN PAGE THAT OPENS ITS OWN SOCKET HEARS ITS OWN SERVICE
   ///   AND NO OTHER APP'S, with a token and as nobody alike (the
   ///   supervisor's service is every page's to ask). That takes in the
   ///   chain's block events, which are the transaction service's: the
   ///   supervisor's page may ask for them, an app's page may not. A
   ///   message that names the page's own service and another app's is
   ///   refused whole: what it asks of its own service is not applied
   ///   either.
   /// - THE ASKS ARE MADE BEFORE THE TOKEN AND BEFORE THE GATED MODE
   ///   (`identityRequired`): one for each distinct service a message
   ///   names, at most `maxUiEventFilters` (64) a message, each a call to
   ///   x-http and from there to the chain's HTTP service. They are
   ///   charged to nobody, also on a node that answers only whom it can
   ///   bill, and no answer is kept: a socket that a page opened pays one
   ///   ask a service with every message that carries a query or a
   ///   subscribe. A refused message whose token has also ended is told
   ///   of the rule (403, or `betweenHostsCode`), not of the token.
   /// - A CLIENT THAT DOES NOT KNOW `betweenHostsCode` READS IT AS A LOST
   ///   CONNECTION: it comes back with the same subscriptions and is
   ///   closed again. The code is not to be tried again, since nothing a
   ///   client says changes the answer. No socket in this tree can meet
   ///   it: every one that names a page is opened at the supervisor's
   ///   origin.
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
