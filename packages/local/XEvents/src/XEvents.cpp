#include <services/local/XEvents.hpp>

#include <psibase/WebSocket.hpp>
#include <psibase/dispatch.hpp>
#include <services/local/XDb.hpp>
#include <services/local/XHttp.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/HttpServerRequest.hpp>
#include <services/system/RTransact.hpp>

#include <algorithm>
#include <chrono>
#include <limits>

using namespace psibase;
using namespace LocalService;
using namespace SystemService;

namespace
{
   HttpReply text(HttpStatus status, std::string_view msg)
   {
      return HttpReply{.status = status, .contentType = "text/html", .body{msg.begin(), msg.end()}};
   }

   // Asks the node to send `socket` these events. False if the node keeps
   // none.
   bool subscribe(std::int32_t socket, std::vector<UiEventFilter> filters)
   {
      auto packed = psio::to_pssz(UiSubscription{std::move(filters)});
      return socketSubscribe(socket, packed) == 0;
   }

   // What the node takes `token` for, checked as the same token on a
   // request to `host` would be, and what a socket that is held to the
   // token keeps of it. The token is a session, an account's or a
   // guest's, where the answer's `session` is `identified()`.
   BoundSession sessionOf(const std::string& host, const std::string& token)
   {
      return to<RTransact>().getBoundSession(HttpRequest{
          .host    = host,
          .method  = "GET",
          .target  = "/",
          .headers = {{"authorization", "Bearer " + token}},
      });
   }

   // Whether the token the socket is held to has expired, by the bound
   // that was kept when the token was looked at: no read.
   bool expired(const EventSocket& socket)
   {
      auto now = std::chrono::duration_cast<std::chrono::seconds>(
                     std::chrono::system_clock::now().time_since_epoch())
                     .count();
      return now > static_cast<std::int64_t>(socket.until);
   }

   // What a client's filter asks of a service's events: the kinds there
   // are and the service's event types. No bit above the kinds: matching
   // never read them, and one of them marks the end filter (below).
   std::uint64_t maskOf(std::optional<std::uint8_t> kinds, std::optional<std::uint64_t> types)
   {
      return ((std::uint64_t{kinds.value_or(0xff)} << eventKindShift) & eventRealKindBits) |
             (types.value_or(eventTypeBits) & eventTypeBits);
   }

   // WHAT THE NODE IS GIVEN FOR A SOCKET (gofractally/psibase#3381): its
   // filters and, where it holds a token and has a filter, THE END FILTER,
   // which says when the socket's sign-in ends. This service is not run
   // when an event is delivered, so the node holds the socket to it: it
   // closes the socket, `tokenNotTakenCode` and `tokenNotTakenReason`,
   // - when a block that is the head carries the accounts service's event
   //   that the account's sign-in number moved (AuthSeqMoved), at or
   //   after `from`: every token made under the number before has ended;
   // - when it has something to send the socket and the clock is past
   //   `until`: the token has expired.
   // It is said in the members a filter has: the service and the type of
   // that event, a mask with the spare bit and NO kind (so it matches no
   // event, and a node that does not know it sends nothing for it), the
   // account as `user` (none for a guest, whom no event ends), the bound
   // of the expiry as `sub` and the block as `from`.
   std::vector<UiEventFilter> given(const EventSocket& socket)
   {
      auto result = socket.filters;
      if (!result.empty() && !socket.token.empty())
         result.push_back({SystemService::Accounts::service,
                           eventSpareBit | SystemService::AuthSeqMoved::eventBit, socket.user,
                           socket.until, socket.from});
      return result;
   }

   // Closes a socket whose token the node does not take, and says so in
   // the close frame (XEvents.hpp, tokenNotTakenCode). The caller returns
   // at once: nothing else is said on the socket.
   void closeTokenNotTaken(std::int32_t socket)
   {
      to<XHttp>().send(socket, closePayload(tokenNotTakenCode, tokenNotTakenReason),
                       WebSocketFlags::close);
   }

   // Closes a socket of this service from a run that is not the socket's
   // own (tokenRetired: the run of the request that gives a token up). The
   // socket may be closing by itself by then, and a send to it would fail
   // that run: so the run first asks to hold the socket open. Where that
   // is refused the socket is on its way out and nothing is to be done.
   void closeFromOutside(std::int32_t socket)
   {
      if (socketSetFlags(socket, SocketFlags::lockClose, SocketFlags::lockClose) != 0)
         return;
      closeTokenNotTaken(socket);
   }

   // The number of the head block: the block an answer is read at. A call
   // sees one state, the head's. It is read from the node's own row, and
   // no query has to be made for it.
   BlockNum headBlock()
   {
      auto mode   = KvMode::read;
      auto prefix = std::span<const char>();
      auto native = Native::Tables{to<XDb>().open(DbId::native, prefix, mode), mode};
      if (auto status = native.open<StatusTable>().get({}); status && status->head)
         return status->head->header.blockNum;
      return 0;
   }

   // The answer to a query, on the socket that asked it
   void answer(std::int32_t socket, QueryResult result)
   {
      to<XHttp>().send(socket, psio::to_pssz(EventSocketMessage{std::move(result)}),
                       WebSocketFlags::binary);
   }

   // A MESSAGE WHOSE TOKEN THE NODE DOES NOT TAKE IS REFUSED WHOLE
   // (XEvents.hpp, tokenNotTakenCode). Where it asks a query, the query is
   // answered `tokenNotTakenStatus` and the socket stays open: one socket
   // serves every app of a page, each app's own token comes with that
   // app's query, and one app's ended token is not to close the others'
   // feed. Where it asks none, the socket is closed and told why. The
   // caller returns at once, having applied nothing of the message.
   void refuseTokenNotTaken(std::int32_t socket, const EventSocketRequest& request)
   {
      if (!request.query)
         return closeTokenNotTaken(socket);
      answer(socket, QueryResult{.sub    = request.query->sub,
                                 .block  = headBlock(),
                                 .status = tokenNotTakenStatus,
                                 .body{tokenNotTakenReason.begin(), tokenNotTakenReason.end()}});
   }

   // WHAT THE RULE BETWEEN TWO APPS' HOSTS SAYS OF THE PAGE THAT OPENED
   // THE SOCKET ASKING `service` (gofractally/psibase#3424): the answer a
   // request of that page to the service's host is refused with, or
   // nothing where the rule lets it through. The chain's HTTP service is
   // asked, which holds the rule in its one place
   // (HttpServer::hostsRefusal, by way of x-http): nothing of the rule is
   // read here. The page is named as a browser names it, in `Origin`; the
   // host is the one the socket was opened at, for the network's root.
   std::optional<HttpReply> askedBetweenHosts(const EventSocket& socket, AccountNumber service)
   {
      return to<XHttp>().hostsRefusal(
          HttpRequest{
              .host    = socket.host,
              .method  = "GET",
              .target  = "/",
              .headers = {{"origin", socket.origin}},
          },
          service);
   }

   // A MESSAGE THAT THE RULE BETWEEN TWO APPS' HOSTS REFUSES IS REFUSED
   // WHOLE (XEvents.hpp, betweenHostsCode), in the shape a message whose
   // token the node does not take is refused in. Where it asks a query,
   // the query is answered what the page's own request is (`refusal`:
   // 403 and the rule's words) and the socket stays open. Where it asks
   // none, the socket is closed and told why: this service's code for
   // it, and those words as the reason. The caller returns at once,
   // having applied nothing of the message.
   void refuseBetweenHosts(std::int32_t              socket,
                           const EventSocketRequest& request,
                           HttpReply                 refusal)
   {
      if (request.query)
         return answer(socket, QueryResult{.sub    = request.query->sub,
                                           .block  = headBlock(),
                                           .status = static_cast<std::uint16_t>(refusal.status),
                                           .body   = std::move(refusal.body)});
      // A close frame's reason is at most `maxCloseReason` bytes of UTF-8,
      // and the node refuses the call for more: what is over is left out,
      // from the first byte of a character on.
      std::string_view words{refusal.body.data(), refusal.body.size()};
      auto             size = std::min(words.size(), maxCloseReason);
      while (size > 0 && size < words.size() &&
             (static_cast<unsigned char>(words[size]) & 0xc0) == 0x80)
         --size;
      to<XHttp>().send(socket, closePayload(betweenHostsCode, words.substr(0, size)),
                       WebSocketFlags::close);
   }
}  // namespace

auto XEvents::serveSys(const HttpRequest& request, std::optional<std::int32_t> socket)
    -> std::optional<HttpReply>
{
   check(getSender() == XHttp::service, "Wrong sender");

   if (request.path() != "/subscribe")
      return {};

   auto reply = webSocketHandshake(request);
   if (!reply)
   {
      auto result    = text(HttpStatus::upgradeRequired, "/subscribe is a websocket endpoint");
      result.headers = {{"Upgrade", "websocket"}};
      return result;
   }
   // A page of another site opens no socket here. A page of one of this
   // network's hosts does, and so does a client that names no origin.
   // WHICH HOST AN ORIGIN NAMES IS READ HERE AS THE RULE BETWEEN TWO APPS'
   // HOSTS READS IT (http_detail::originOfNetwork;
   // gofractally/psibase#3424): the page that is kept below is held by
   // that rule to what it may ask (recv). Read here by another function,
   // as it was, a hand-written `Origin: https://other.example/.<root>`
   // was a host of the network at this door and another site to the
   // rule: let in as a page, and then held as none.
   const auto named = request.getHeader("origin");
   if (named && !http_detail::originOfNetwork(*named, to<XHttp>().rootHost(request.host)))
      return text(HttpStatus::badRequest, "Cross-origin request refused");

   // NOTHING OF THIS REQUEST SAYS WHO THE SOCKET IS. No session is read
   // here: not the host's cookie, which a browser sends with a socket that
   // a page of any host of the network opens (gofractally/psibase#3386),
   // and not a token in the Authorization header. Every socket opens as
   // nobody, and the one road to being somebody is a `token` message
   // (recv). So a socket that reads as somebody holds that somebody's
   // token, and the token can be looked at again while the socket is open
   // (gofractally/psibase#2817): somebody taken from this request would
   // be kept for as long as the socket lives.
   // THE PAGE THAT OPENED THE SOCKET IS KEPT (gofractally/psibase#3424):
   // the Origin of this request, which a browser writes and a page cannot.
   // Not for who the socket is. What a message on the socket asks of a
   // service, by a query or by a subscribe, is asked by that page, and is
   // held to what the page's own request to that service's host is held
   // to (recv). A client that names no origin is no page.
   std::string origin;
   if (named)
      origin = std::string{*named};
   to<XHttp>().accept(*socket, *reply);
   auto table = open<EventSocketTable>();
   PSIBASE_SUBJECTIVE_TX
   {
      // (a copy: the section may be run again)
      table.put({.socket = *socket, .host = request.host, .origin = origin});
      to<XHttp>().setCallback(*socket, MethodNumber{"recv"}, MethodNumber{"close"});
   }
   return {};
}

void XEvents::recv(std::int32_t socket, psio::pssz_view<std::vector<char>> data, std::uint32_t flags)
{
   check(getSender() == XHttp::service, "Wrong sender");
   std::optional<EventSocket> row;
   auto                       table = open<EventSocketTable>();
   PSIBASE_SUBJECTIVE_TX
   {
      row = table.get(socket);
   }
   check(row.has_value(), "Not a socket of this service");
   // Typed at both ends: the packed request, in a binary message. A
   // client that sends anything else is told at once, by the socket
   // closing, and is not left waiting for an answer.
   std::span<const char> packed = data;
   if (flags != WebSocketFlags::binary || !psio::validate_pssz<EventSocketRequest>(packed).ok())
   {
      to<XHttp>().asyncClose(socket);
      return;
   }
   auto request = psio::from_pssz<EventSocketRequest>(psio::trusted{packed});
   // A query is a small request. One that is not is refused the same way.
   if (request.query &&
       (request.query->target.size() > maxQueryTarget ||
        // The socket names the service asked; it is not a page asking
        // through an app's host (gofractally/psibase#2328)
        request.query->target.starts_with("/proxy/") ||
        (request.query->body && request.query->body->size() > maxQueryBody) ||
        (request.query->method && request.query->method->size() > 16) ||
        (request.query->contentType && request.query->contentType->size() > 128)))
   {
      to<XHttp>().asyncClose(socket);
      return;
   }
   // WHAT A PAGE MAY ASK (XEvents.hpp, "WHAT A PAGE MAY ASK OVER ITS
   // SOCKET"; gofractally/psibase#3424). A query is a request of the page
   // that opened the socket to the service it names, and a subscribe asks
   // for that service's events as the socket's account. Both are held to
   // the rule between two apps' hosts, as that page's own request to the
   // service's host is: the chain's HTTP service is asked of every
   // service the message names in either. A message that names one the
   // rule refuses the page is REFUSED WHOLE, and BEFORE ITS TOKEN IS
   // LOOKED AT: this comes first of all that a message asks, so nothing
   // of the message has been applied. An `unsubscribe` asks nothing of a
   // service, and names what it likes. A socket that names no page (a
   // client that is no browser) is not what the rule is about: nothing is
   // asked for it.
   if (!row->origin.empty() && (request.query || request.subscribe))
   {
      // Each service once. More of them than a socket may hold filters of
      // is refused in the words it is refused in below, before anything
      // is asked of another service.
      std::vector<AccountNumber> named;
      auto                       name = [&](AccountNumber service)
      {
         if (std::find(named.begin(), named.end(), service) != named.end())
            return;
         check(named.size() < maxUiEventFilters, "Too many subscriptions");
         named.push_back(service);
      };
      if (request.query)
         name(request.query->service);
      if (request.subscribe)
         for (const auto& filter : *request.subscribe)
            name(filter.service);
      for (auto service : named)
      {
         if (auto refusal = askedBetweenHosts(*row, service))
         {
            refuseBetweenHosts(socket, request, std::move(*refusal));
            return;
         }
      }
   }
   // To tell whether this message changed what the node is given for
   // the socket
   const auto before = psio::to_pssz(given(*row));
   // ... and whether it changed who the socket is
   const auto wasUser  = row->user;
   const bool wasGuest = row->guest;
   // ... and whether it brought a token the socket was not held to
   bool newToken = false;

   if (request.token && request.token->empty())
   {
      // Signed out: what follows is read as nobody
      row->user  = {};
      row->guest = false;
      row->token.clear();
      row->tokenId.clear();
      row->until = 0;
      row->from  = 0;
   }
   else if (request.token)
   {
      // The head is read BEFORE the look (gofractally/psibase#3381): a
      // block that moves the account's number after this one ends the
      // socket, also where the look below should have seen a later state
      // than this read.
      const auto head = headBlock();
      // Checked as the same token on a request to this host would be
      auto  bound   = sessionOf(row->host, *request.token);
      auto& session = bound.session;
      if (!session.identified())
      {
         // Not "nobody instead": the client believes it is reading as an
         // account, and would wait for events that never come. Told why,
         // and before anything else of this message is looked at: the
         // socket keeps whom it was signed in as and what it was
         // subscribed to, and its row is not written.
         refuseTokenNotTaken(socket, request);
         return;
      }
      // What follows is read as this account (a guest's token: as nobody,
      // by somebody the node knows). What is already subscribed to keeps
      // the account it was made under, where it is kept (below).
      row->user  = session.user.value_or(AccountNumber{});
      row->guest = !session.user;
      // THE SOCKET IS HELD TO THIS TOKEN from here on, and to no other
      // (gofractally/psibase#3381): a close for an ended sign-in speaks of
      // the token the socket was last given. The token it has, said
      // again, leaves what was kept of it as it is.
      if (row->token != *request.token)
      {
         newToken     = true;
         row->token   = *request.token;
         row->tokenId = std::move(bound.id);
         row->until   = static_cast<std::uint32_t>(
             std::clamp<std::int64_t>(bound.exp, 0, std::numeric_limits<std::uint32_t>::max()));
         row->from = head + 1;
      }
   }
   else if ((request.subscribe || request.query) && !row->token.empty())
   {
      // A SIGN-IN CAN END WHILE ITS SOCKET IS OPEN (gofractally/psibase#2817):
      // the account's keys change, the token is given up, or it expires.
      // So the token the socket holds is looked at again each time the
      // socket asks for something that is read as its account: a
      // subscribe, whose filter carries the account, and a query. A
      // request that carries a token has it looked at every time, and
      // this is the same. (A message that brings a token itself has just
      // had it looked at, above.) A token that is no longer a session
      // closes the socket, as a refused token message without a query
      // does, before anything else of this message is looked at: an
      // unsubscribe in it is not done, and no filter is made. The query
      // is not answered as nobody instead: the client believes it reads
      // as the account, and could not tell that answer from the
      // account's own.
      //
      // A message that only unsubscribes asks for nothing to be read as
      // anybody. It gets no look, and is applied below.
      // (Past the bound kept with the token the look is not needed.)
      if (expired(*row) || !sessionOf(row->host, row->token).session.identified())
      {
         closeTokenNotTaken(socket);
         return;
      }
   }
   // A FILTER LIVES ONLY AS LONG AS THE SOCKET IS THE ACCOUNT THAT MADE IT
   // (XEvents.hpp, 7; gofractally/psibase#3381). A filter reads as the
   // account it was made under. The moment a message makes the socket stop
   // being that account (the empty token, a token of another account, a
   // guest's), every filter made as it is dropped, WHATEVER ELSE THE
   // MESSAGE CARRIES: what the message asks is applied below, as whom its
   // token said. Were they kept where the token comes with something (as
   // they were: an unsubscribe that names nothing was enough), a socket
   // would go on reading as an account whose token it no longer holds, and
   // nothing that ends that account's sign-in would close it.
   //
   // What the socket made as nobody stays where it becomes an account: it
   // reads what is public. (The feed of a page of many apps opens as
   // nobody or as a guest, and then sends each app's query with the
   // person's token for that app: one account.) And a token of the same
   // account changes nothing here.
   if (wasUser != AccountNumber{} && row->user != wasUser)
      std::erase_if(row->filters, [&](const auto& f) { return f.user == wasUser; });
   // A TOKEN THAT COMES ALONE AND MAKES THE SOCKET SOMEBODY ELSE DROPS
   // EVERYTHING THE SOCKET HAD, what it made as nobody too. A client that
   // says a new token, or an empty one, and nothing else is one whose user
   // changed (a page's own events): what it was sent before ends here,
   // whatever it asks next. ALONE is a message with a token and no other
   // member, not an unsubscribe either. The node is told of the empty set
   // below, as of every change.
   if (request.token && !request.unsubscribe && !request.subscribe && !request.query &&
       (row->user != wasUser || row->guest != wasGuest))
      row->filters.clear();
   // On a node that answers only whom it can bill (the identity gate,
   // gofractally/psibase#2285) the socket is held to what a request would
   // be: nobody without a token is refused (false: the socket is closed),
   // so "public" means public to those the node serves, as it does for a
   // query. A guest, who is on the way to an account and nowhere else, is
   // told of blocks and nothing more (`mask` is narrowed to that).
   const bool gated = to<XHttp>().identityRequired();
   // Such a node tells nobody nothing: a socket that is nobody there keeps
   // no filter, whoever it was when it made one (a guest, who was told of
   // blocks, made nobody with a message that is not a token alone;
   // gofractally/psibase#3381).
   if (gated && row->user == AccountNumber{} && !row->guest)
      row->filters.clear();
   auto mayRead = [&](AccountNumber service, std::uint64_t& mask) -> bool
   {
      if (!gated || row->user != AccountNumber{})
         return true;
      if (!row->guest || service != blockEventService)
         return false;
      mask &= eventKindBit(EventKind::ui) | blockEventBit;
      return true;
   };
   if (request.unsubscribe)
   {
      for (auto service : *request.unsubscribe)
         std::erase_if(row->filters, [&](const auto& f) { return f.service == service; });
   }
   if (request.subscribe)
   {
      for (const auto& filter : *request.subscribe)
      {
         std::uint64_t mask = maskOf(filter.kinds, filter.mask);
         if (!mayRead(filter.service, mask))
         {
            to<XHttp>().asyncClose(socket);
            return;
         }
         std::erase_if(row->filters, [&](const auto& f) { return f.service == filter.service; });
         row->filters.push_back({filter.service, mask, row->user, 0, 0});
      }
   }
   if (request.query)
   {
      const auto&   q    = *request.query;
      std::uint64_t mask = maskOf(q.kinds, q.mask);
      if (!mayRead(q.service, mask))
      {
         to<XHttp>().asyncClose(socket);
         return;
      }
      // The block the answer is read at: this call sees one state, the
      // head's, and the query below reads the same.
      const BlockNum block = headBlock();

      HttpRequest http{
          .host   = q.service.str() + "." + to<XHttp>().rootHost(row->host),
          .method = q.method.value_or(q.body ? "POST" : "GET"),
          .target = q.target,
      };
      if (q.body)
      {
         http.contentType = q.contentType.value_or("application/graphql");
         http.body.assign(q.body->begin(), q.body->end());
      }
      if (!row->token.empty())
         http.headers.push_back({"authorization", "Bearer " + row->token});
      // THE PAGE THAT OPENED THE SOCKET ASKS (gofractally/psibase#3424): the
      // request names it, as a browser names the page of a request that
      // comes by itself. The chain's HTTP service holds the query to the
      // rule between two apps' hosts by it (HttpServer::query, which asks
      // http_detail::betweenHosts as serve does): a road that answers a
      // request holds the rule itself, whoever calls it. (This message
      // was asked the same above, before anything of it was applied, so a
      // refusal is not expected from here.) The rule is read in that one
      // place and not here. Nothing else of the opening request is passed
      // on, and a client's message cannot name an origin.
      if (!row->origin.empty())
         http.headers.push_back({"origin", row->origin});
      auto reply = to<XHttp>().query(std::move(http));

      QueryResult result{.sub    = q.sub,
                         .block  = block,
                         .status = reply ? static_cast<std::uint16_t>(reply->status)
                                         : std::uint16_t{404}};
      if (reply)
         result.body = std::move(reply->body);
      // Before the subscription below is made, so that the answer is on
      // the socket ahead of the events that follow it
      answer(socket, std::move(result));

      std::erase_if(row->filters, [&](const auto& f) { return f.service == q.service; });
      row->filters.push_back({q.service, mask, row->user, q.sub, block + 1});
   }
   // (the end filter is one of the filters the node counts)
   auto wanted = given(*row);
   check(wanted.size() <= maxUiEventFilters, "Too many subscriptions");
   PSIBASE_SUBJECTIVE_TX
   {
      table.put(*row);
   }
   // A TOKEN GIVEN UP BETWEEN THE LOOK AND THIS ROW
   // (gofractally/psibase#3381). r-transact tells this service of a token
   // that is given up, and its sockets are found by the row just written
   // (tokenRetired). A token given up after the look above and before
   // that write found no row, and the row would hold a token that is no
   // session, with nothing left to say so. So a token the socket was not
   // held to is looked at once more, now that the row is there: one that
   // is given up from here on finds it.
   if (newToken && !sessionOf(row->host, row->token).session.identified())
   {
      closeTokenNotTaken(socket);
      return;
   }
   // A message that leaves what the node is given for the socket as it
   // was changes nothing on the node. (A renewed token does change it:
   // the end of the socket's sign-in is another.)
   if (psio::to_pssz(wanted) == before)
      return;
   // The node takes the whole set each time; it replaces the socket's
   // subscription between two blocks, so nothing already subscribed to is
   // missed, and what goes on is not sent again. It fails on a node that
   // keeps no events: nothing to wait for.
   if (!subscribe(socket, std::move(wanted)))
      to<XHttp>().asyncClose(socket);
}

void XEvents::tokenRetired(std::string id)
{
   check(getSender() == RTransact::service, "Wrong sender");
   // (a socket that holds no token has no id, and none is retired under none)
   if (id.empty())
      return;
   std::vector<std::int32_t> held;
   auto                      table = open<EventSocketTable>();
   PSIBASE_SUBJECTIVE_TX
   {
      held.clear();
      for (auto row : table.getIndex<1>().subindex(id))
         held.push_back(row.socket);
   }
   // Each is closed as a socket is whose own message brings a token the
   // node does not take: its row goes when the socket has closed (close).
   for (auto socket : held)
      closeFromOutside(socket);
}

void XEvents::close(std::int32_t socket)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto table = open<EventSocketTable>();
   PSIBASE_SUBJECTIVE_TX
   {
      table.erase(socket);
   }
}

PSIBASE_DISPATCH(XEvents)
