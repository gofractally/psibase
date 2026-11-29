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

   // Who is asking is decided here and nowhere else.
   AccountNumber user;
   if (chainIsBooted())
   {
      if (auto found = to<RTransact>().getUser(request))
         user = *found;
   }

   to<XHttp>().accept(*socket, *reply);
   auto table = open<EventSocketTable>();
   PSIBASE_SUBJECTIVE_TX
   {
      table.put({.socket = *socket, .user = user, .host = request.host, .filters = {}});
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
   auto bytes   = data.unpack();
   auto request = psio::from_ijson<EventSocketRequest>(bytes);

   if (request.token)
   {
      // Checked as the same token on a request to this host would be
      auto found = to<RTransact>().getUser(HttpRequest{
          .host    = row->host,
          .method  = "GET",
          .target  = "/",
          .headers = {{"authorization", "Bearer " + *request.token}},
      });
      if (!found)
      {
         // Not "nobody instead": the client believes it is reading as an
         // account, and would wait for events that never come.
         to<XHttp>().asyncClose(socket);
         return;
      }
      // Whatever was subscribed to was read as somebody else
      row->user = *found;
      row->filters.clear();
   }
   if (request.unsubscribe)
   {
      for (auto service : *request.unsubscribe)
         std::erase_if(row->filters, [&](const auto& f) { return f.service == service; });
   }
   if (request.subscribe)
   {
      for (const auto& filter : *request.subscribe)
      {
         std::erase_if(row->filters, [&](const auto& f) { return f.service == filter.service; });
         row->filters.push_back(
             {filter.service,
              (std::uint64_t{filter.kinds.value_or(0xff)} << eventKindShift) |
                  (filter.mask.value_or(eventTypeBits) & eventTypeBits),
              row->user});
      }
   }
   check(row->filters.size() <= maxUiEventFilters, "Too many subscriptions");
   PSIBASE_SUBJECTIVE_TX
   {
      table.put(*row);
   }
   // The node takes the whole set each time; it replaces the socket's
   // subscription between two blocks, so nothing already subscribed to is
   // missed. It fails on a node that keeps no events: nothing to wait for.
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
