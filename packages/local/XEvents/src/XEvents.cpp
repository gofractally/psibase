#include <services/local/XEvents.hpp>

#include <psibase/WebSocket.hpp>
#include <psibase/dispatch.hpp>
#include <services/local/XDb.hpp>
#include <services/local/XHttp.hpp>
#include <services/system/RTransact.hpp>

using namespace psibase;
using namespace LocalService;
using namespace SystemService;

namespace
{
   bool chainIsBooted()
   {
      auto mode   = KvMode::read;
      auto prefix = std::span<const char>();
      auto native = Native::Tables{to<XDb>().open(DbId::native, prefix, mode), mode};
      auto row    = native.open<StatusTable>().get({});
      return row && row->head;
   }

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
   // A page of another site must not be able to read what the signed-in
   // account may see: a browser sends the session with any WebSocket.
   if (request.getHeader("origin") && allowCorsSubdomains(request).empty())
      return text(HttpStatus::badRequest, "Cross-origin request refused");

   // The socket reads as nobody until it sends a token, whatever session
   // came with the connection: a token is for one app (it is good at that
   // app's host only), and a socket serves many.
   to<XHttp>().accept(*socket, *reply);
   auto table = open<EventSocketTable>();
   PSIBASE_SUBJECTIVE_TX
   {
      table.put({.socket = *socket, .host = request.host, .filters = {}});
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
        (request.query->body && request.query->body->size() > maxQueryBody) ||
        (request.query->method && request.query->method->size() > 16) ||
        (request.query->contentType && request.query->contentType->size() > 128)))
   {
      to<XHttp>().asyncClose(socket);
      return;
   }
   // To tell whether this message changed what the socket receives
   const auto before = psio::to_pssz(row->filters);

   // The token is kept and checked where it is used: it is for one app,
   // so whether it is any good depends on the service asked of.
   if (request.token)
      row->token = *request.token;
   // Who `service` is read as, and whether the socket may read it at all
   // (false: it is closed).
   //
   // Without a token: nobody. With an account's token: that account, if
   // the token was issued for `service` (it is checked as on a request to
   // that service's host). With a guest's token: nobody. Any other token is
   // refused, not read as nobody: the client believes it is reading as an
   // account, and would wait for events that never come.
   //
   // On a node that answers only whom it can bill (the identity gate,
   // gofractally/psibase#2285) the socket is held to what a request would
   // be: nobody without a token is refused, so "public" means public to
   // those the node serves, as it does for a query. A guest, who is on the
   // way to an account and nowhere else, is told of blocks and nothing
   // more (`mask` is narrowed to that).
   const bool gated  = to<XHttp>().identityRequired();
   auto       readAs = [&](AccountNumber service, AccountNumber& user, std::uint64_t& mask) -> bool
   {
      user = {};
      if (row->token.empty())
         return !gated;
      auto session = to<RTransact>().getSession(HttpRequest{
          .host    = service.str() + "." + to<XHttp>().rootHost(row->host),
          .method  = "GET",
          .target  = "/",
          .headers = {{"authorization", "Bearer " + row->token}},
      });
      if (session.user)
      {
         user = *session.user;
         return true;
      }
      if (session.guest.empty())
         return false;
      if (gated)
      {
         if (service != blockEventService)
            return false;
         mask &= eventKindBit(EventKind::ui) | blockEventBit;
      }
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
         AccountNumber user;
         std::uint64_t mask = (std::uint64_t{filter.kinds.value_or(0xff)} << eventKindShift) |
                              (filter.mask.value_or(eventTypeBits) & eventTypeBits);
         if (!readAs(filter.service, user, mask))
         {
            to<XHttp>().asyncClose(socket);
            return;
         }
         std::erase_if(row->filters, [&](const auto& f) { return f.service == filter.service; });
         row->filters.push_back({filter.service, mask, user, 0, 0});
      }
   }
   if (request.query)
   {
      const auto&   q = *request.query;
      AccountNumber user;
      std::uint64_t mask = (std::uint64_t{q.kinds.value_or(0xff)} << eventKindShift) |
                           (q.mask.value_or(eventTypeBits) & eventTypeBits);
      if (!readAs(q.service, user, mask))
      {
         to<XHttp>().asyncClose(socket);
         return;
      }
      // The block the answer is read at: this call sees one state, the
      // head's, and the query below reads the same.
      BlockNum block = 0;
      {
         auto mode   = KvMode::read;
         auto prefix = std::span<const char>();
         auto native = Native::Tables{to<XDb>().open(DbId::native, prefix, mode), mode};
         if (auto status = native.open<StatusTable>().get({}); status && status->head)
            block = status->head->header.blockNum;
      }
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
      auto reply = to<XHttp>().query(std::move(http));

      QueryResult result{.sub    = q.sub,
                         .block  = block,
                         .status = reply ? static_cast<std::uint16_t>(reply->status)
                                         : std::uint16_t{404}};
      if (reply)
         result.body = std::move(reply->body);
      // Before the subscription below is made, so that the answer is on
      // the socket ahead of the events that follow it
      to<XHttp>().send(socket, psio::to_pssz(EventSocketMessage{std::move(result)}),
                       WebSocketFlags::binary);

      std::erase_if(row->filters, [&](const auto& f) { return f.service == q.service; });
      row->filters.push_back({q.service, mask, user, q.sub, block + 1});
   }
   check(row->filters.size() <= maxUiEventFilters, "Too many subscriptions");
   PSIBASE_SUBJECTIVE_TX
   {
      table.put(*row);
   }
   // A message that only says who is asking changes nothing on the node
   if (psio::to_pssz(row->filters) == before)
      return;
   // The node takes the whole set each time; it replaces the socket's
   // subscription between two blocks, so nothing already subscribed to is
   // missed, and what goes on is not sent again. It fails on a node that
   // keeps no events: nothing to wait for.
   if (!subscribe(socket, row->filters))
      to<XHttp>().asyncClose(socket);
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
