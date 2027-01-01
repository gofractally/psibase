#include <services/local/XIntro.hpp>

#include <algorithm>
#include <chrono>
#include <psibase/WebSocket.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XDb.hpp>
#include <services/local/XHttp.hpp>
#include <services/system/Accounts.hpp>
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

   std::int64_t nowMs()
   {
      return std::chrono::duration_cast<std::chrono::milliseconds>(
                 std::chrono::system_clock::now().time_since_epoch())
          .count();
   }

   // Any page may ask: what says who is asking is the token in the request,
   // which no browser adds by itself. No cookie is ever read here.
   HttpReply text(HttpStatus status, std::string_view msg)
   {
      return HttpReply{.status      = status,
                       .contentType = "text/plain",
                       .body{msg.begin(), msg.end()},
                       .headers = allowCors()};
   }

   // The account a request's `Authorization: Bearer` names on this node.
   // Never a cookie's: a browser sends those with a request any page makes.
   std::optional<AccountNumber> bearerOf(const HttpRequest& request)
   {
      if (!request.getHeader("authorization") || !chainIsBooted())
         return {};
      HttpRequest asked{.host = request.host, .method = "GET", .target = "/"};
      for (const auto& header : request.headers)
         if (header.matches("authorization"))
            asked.headers.push_back(header);
      auto session = to<RTransact>().getSession(std::move(asked));
      if (!session.bearer || !session.user)
         return {};
      return session.user;
   }

   std::string randomTicket()
   {
      unsigned char raw[16];
      raw::getRandom(reinterpret_cast<char*>(raw), sizeof(raw));
      static constexpr char digits[] = "0123456789abcdef";
      std::string           out;
      for (auto byte : raw)
      {
         out += digits[byte >> 4];
         out += digits[byte & 15];
      }
      return out;
   }

   // An instance id: 64 random bits, never 0.
   std::uint64_t randomInstance()
   {
      std::uint64_t id = 0;
      while (id == 0)
         raw::getRandom(reinterpret_cast<char*>(&id), sizeof(id));
      return id;
   }

   struct TicketQuery
   {
      std::string ticket;
      PSIO_REFLECT(TicketQuery, ticket)
   };

   constexpr std::uint32_t fullUnits = introBurst * 1000;

   // What the account's allowance holds at `now`. (Thousandths: a
   // millisecond gains `introPerSecond` of them.)
   std::uint32_t unitsAt(const IntroRateRow& row, std::int64_t now)
   {
      auto elapsed = std::max<std::int64_t>(0, now - row.at);
      auto gained  = std::min<std::int64_t>(fullUnits, elapsed * introPerSecond);
      return static_cast<std::uint32_t>(std::min<std::int64_t>(fullUnits, row.units + gained));
   }

   void say(std::int32_t socket, IntroMessage&& message)
   {
      to<XHttp>().send(socket, psio::to_pssz(message), WebSocketFlags::binary);
   }

   void answer(std::int32_t socket, std::uint32_t id, IntroStatus status)
   {
      say(socket, IntroMessage{.result = IntroResult{id, static_cast<std::uint8_t>(status)}});
   }
   constexpr std::uint8_t openStream = 240, writeStream = 241, closeStream = 242, streamData = 243,
                          streamEnd = 244;
   bool                   enabled(AccountNumber service)
   {
      auto row = XIntro{}.open<IntroPolicyTable>().get({});
      return (row ? std::ranges::contains(row->services, service) : service == AccountNumber{"x-rooms"}) &&
             Native::subjective(KvMode::read).open<CodeTable>().get(service).has_value();
   }

   bool dispatchStream(const IntroStream&       stream,
                       AccountNumber            user,
                       std::uint8_t             kind,
                       const std::vector<char>& data)
   {
      // A local service can publish to its own handles during its callback.
      auto guard  = XIntro{}.recurse();
      auto result = call(XIntro::service, stream.service, MethodNumber{"uiStream"},
                         psio::to_pssz(std::tuple(stream.handle, user, stream.app, kind, data)));
      return psio::validate_pssz<bool>(result).ok() && psio::from_pssz<bool>(result);
   }

   IntroStatus routeStream(const IntroSocketRow& owner, const IntroSend& msg)
   {
      if (!msg.instance || !*msg.instance || !msg.app.value || msg.kind > closeStream ||
          (msg.kind == closeStream && !msg.data.empty()))
         return IntroStatus::invalid;
      auto                       streams = XIntro{}.open<IntroStreamTable>();
      auto                       index   = streams.getIndex<1>();
      auto                       key     = std::tuple(owner.socket, *msg.instance);
      std::optional<IntroStream> selected;
      PSIBASE_SUBJECTIVE_TX
      {
         selected.reset();
         if (enabled(msg.to))
         {
            auto existing = index.get(key);
            if (msg.kind == openStream)
            {
               std::size_t n = 0;
               for (auto stream : index.subindex(owner.socket))
                  ++n;
               if (!existing && n < maxIntroApps)
               {
                  auto handle = randomInstance();
                  if (!streams.get(handle))
                  {
                     selected = IntroStream{handle,        owner.socket, owner.instance,
                                            *msg.instance, msg.app,      msg.to};
                     streams.put(*selected);
                  }
               }
            }
            else if (existing && existing->connection == owner.instance &&
                     existing->service == msg.to && existing->app == msg.app)
            {
               selected = existing;
               if (msg.kind == closeStream)
                  streams.remove(*existing);
            }
         }
      }
      if (!selected)
         return IntroStatus::invalid;
      if (dispatchStream(*selected, owner.account, msg.kind, msg.data))
         return IntroStatus::accepted;
      if (msg.kind == openStream)
      {
         PSIBASE_SUBJECTIVE_TX
         {
            streams.erase(selected->handle);
         }
      }
      return IntroStatus::invalid;
   }
}  // namespace

auto XIntro::serveSys(const HttpRequest& request, std::optional<std::int32_t> socket)
    -> std::optional<HttpReply>
{
   check(getSender() == XHttp::service, "Wrong sender");

   auto path = request.path();
   if (request.method == "OPTIONS" && (path == "/ticket" || path == "/socket"))
      return HttpReply{.headers = allowCors()};

   if (path == "/streams")
   {
      if (request.method != "PUT")
         return HttpReply::methodNotAllowed(request);
      if (request.getHeader("origin"))
         return text(HttpStatus::forbidden, "operator only");
      if (auto reply = to<XAdmin>().checkAuth(request, socket))
         return reply;
      if (request.contentType != "application/json" || request.body.size() > 512)
         return text(HttpStatus::badRequest, "bad policy");
      auto policy = psio::from_ijson<IntroPolicy>(request.body);
      check(policy.services.size() <= 16, "too many services");
      std::vector<std::pair<IntroStream, AccountNumber>> removed;
      PSIBASE_SUBJECTIVE_TX
      {
         removed.clear();
         auto code = Native::subjective(KvMode::read).open<CodeTable>();
         for (auto a : policy.services)
            check(a != service && code.get(a).has_value(), "installed local service required");
         auto streams = open<IntroStreamTable>();
         auto sockets = open<IntroSocketTable>();
         for (auto item : streams.getIndex<0>())
         {
            if (!std::ranges::contains(policy.services, item.service))
            {
               auto socket = sockets.get(item.socket);
               removed.emplace_back(item, socket && socket->instance == item.connection
                                              ? socket->account
                                              : AccountNumber{});
            }
         }
         for (const auto& entry : removed)
            streams.remove(entry.first);
         open<IntroPolicyTable>().put(policy);
      }
      for (const auto& [item, account] : removed)
      {
         if (!account.value)
            continue;
         say(item.socket, IntroMessage{.delivery = IntroDelivery{
                                           item.service, item.app, streamEnd, {}, item.channel}});
         if (Native::subjective(KvMode::read).open<CodeTable>().get(item.service))
            dispatchStream(item, account, closeStream, {});
      }
      return HttpReply{.status = HttpStatus::ok};
   }
   if (path == "/ticket")
   {
      if (request.method != "POST")
         return text(HttpStatus::methodNotAllowed, "POST /ticket");
      auto account = bearerOf(request);
      if (!account)
         return text(HttpStatus::unauthorized, "An account's login token is required");
      IntroTicketRow row{randomTicket(), *account, nowMs() + introTicketSeconds * 1000};
      auto           tickets = open<IntroTicketTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         // Those nobody came for go.
         std::vector<IntroTicketRow> expired;
         for (auto old : tickets.getIndex<0>())
            if (old.exp < row.exp - introTicketSeconds * 1000)
               expired.push_back(std::move(old));
         for (const auto& old : expired)
            tickets.remove(old);
         tickets.put(row);
      }
      HttpReply reply{.contentType = "application/json", .headers = allowCors()};
      reply.headers.push_back({"Cache-Control", "no-store"});
      psio::to_ijson(IntroTicket{row.ticket}, reply.body);
      return reply;
   }

   if (path != "/socket")
      return {};

   auto reply = webSocketHandshake(request);
   if (!reply)
   {
      auto result    = text(HttpStatus::upgradeRequired, "/socket is a websocket endpoint");
      result.headers = {{"Upgrade", "websocket"}};
      return result;
   }

   // Who the socket is: decided here and nowhere else. A ticket is good
   // once; a socket that names nobody is not opened.
   std::optional<AccountNumber> account = bearerOf(request);
   if (!account)
   {
      auto asked   = request.query<TicketQuery>().ticket;
      auto tickets = open<IntroTicketTable>();
      auto now     = nowMs();
      PSIBASE_SUBJECTIVE_TX
      {
         account.reset();
         if (auto row = tickets.get(asked); !asked.empty() && row)
         {
            if (row->exp >= now)
               account = row->account;
            tickets.remove(*row);
         }
      }
   }
   if (!account)
      return text(HttpStatus::unauthorized, "A ticket or an account's login token is required");

   auto        sockets = open<IntroSocketTable>();
   std::size_t held    = 0;
   PSIBASE_SUBJECTIVE_TX
   {
      held = 0;
      for (auto row : sockets.getIndex<1>().subindex(*account))
         ++held;
   }
   if (held >= maxIntroSockets)
      return text(HttpStatus::tooManyRequests, "Too many connections of this account");

   to<XHttp>().accept(*socket, *reply);
   auto instance = randomInstance();
   PSIBASE_SUBJECTIVE_TX
   {
      sockets.put({.socket = *socket, .account = *account, .apps = {}, .instance = instance});
      to<XHttp>().setCallback(*socket, MethodNumber{"recv"}, MethodNumber{"close"});
   }
   say(*socket, IntroMessage{.hello = IntroHello{*account, instance}});
   return {};
}

void XIntro::recv(std::int32_t socket, psio::pssz_view<std::vector<char>> data, std::uint32_t flags)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto                          sockets = open<IntroSocketTable>();
   auto                          present = open<IntroPresentTable>();
   auto                          rates   = open<IntroRateTable>();
   std::optional<IntroSocketRow> row;
   bool                          allowed = false;
   auto                          now     = nowMs();
   PSIBASE_SUBJECTIVE_TX
   {
      row = sockets.get(socket);
      if (row)
      {
         // One unit for each message, whatever it asks.
         auto rate  = rates.get(row->account).value_or(IntroRateRow{row->account, fullUnits, now});
         auto units = unitsAt(rate, now);
         allowed    = units >= 1000;
         rates.put({row->account, allowed ? units - 1000 : units, now});
      }
   }
   check(row.has_value(), "Not a socket of this service");

   std::span<const char> packed = data;
   // Read before it is unpacked: a blob over the cap is refused by its
   // size alone. (The record around a blob of the cap is well under this.)
   if (flags != WebSocketFlags::binary || packed.size() > maxIntroBlob + 1024 ||
       !psio::validate_pssz<IntroRequest>(packed).ok())
   {
      if (flags == WebSocketFlags::binary && packed.size() > maxIntroBlob + 1024)
         answer(socket, 0, IntroStatus::tooLarge);
      else
         to<XHttp>().asyncClose(socket);
      return;
   }
   auto request = psio::from_pssz<IntroRequest>(psio::trusted{packed});
   auto id      = request.send ? request.send->id : 0;
   if (!allowed && !(request.send && request.send->kind == closeStream && !request.present))
      return answer(socket, id, IntroStatus::rate);

   if (request.present)
   {
      auto& apps = *request.present;
      std::ranges::sort(apps, {}, &AccountNumber::value);
      auto dup = std::ranges::unique(apps, {}, &AccountNumber::value);
      apps.erase(dup.begin(), dup.end());
      if (apps.size() > maxIntroApps || std::ranges::contains(apps, AccountNumber{}))
         return answer(socket, id, IntroStatus::invalid);
      PSIBASE_SUBJECTIVE_TX
      {
         for (auto app : row->apps)
            present.erase(std::tuple(row->account, app, socket));
         for (auto app : apps)
            present.put({row->account, app, socket});
         sockets.put({socket, row->account, apps, row->instance});
      }
      row->apps = apps;
   }

   if (request.send)
   {
      auto& send = *request.send;
      // SAFETY: asked at each send and not when the socket opens, so a
      // socket opened before its account was frozen sends nothing after.
      if (frozenByItsOwner(row->account))
         return answer(socket, id, IntroStatus::frozen);
      if (send.data.size() > maxIntroBlob)
         return answer(socket, id, IntroStatus::tooLarge);
      if (send.kind >= openStream)
         return answer(socket, id, routeStream(*row, send));
      // The label is one for both ends, and the sender holds it here: what
      // is sent as (A, app) goes to (B, app), and B's answer has a way back.
      if (!std::ranges::contains(row->apps, send.app))
         return answer(socket, id, IntroStatus::notPresent);
      std::vector<std::int32_t> targets;
      PSIBASE_SUBJECTIVE_TX
      {
         targets.clear();
         for (auto to : present.getIndex<0>().subindex(std::tuple(send.to, send.app)))
         {
            if (to.socket == socket)
               continue;
            if (send.instance)
            {
               // Only the one connection it names.
               auto named = sockets.get(to.socket);
               if (!named || named->instance != *send.instance)
                  continue;
            }
            targets.push_back(to.socket);
         }
      }
      if (send.instance && targets.empty())
         return answer(socket, id, IntroStatus::noInstance);
      if (!targets.empty())
      {
         auto message = psio::to_pssz(
             IntroMessage{.delivery = IntroDelivery{row->account, send.app, send.kind,
                                                    std::move(send.data), row->instance}});
         // Passed on and forgotten. A socket that is closing takes nothing:
         // the sender is told the same either way.
         for (auto target : targets)
            psibase::socketSend(target, message, WebSocketFlags::binary);
      }
   }
   answer(socket, id, IntroStatus::accepted);
}

void XIntro::publish(std::vector<std::uint64_t> handles, std::vector<char> data)
{
   check(handles.size() <= 512 && data.size() <= 65536, "stream publish too large");
   auto service = getSender();
   auto sockets = open<IntroSocketTable>();
   auto streams = open<IntroStreamTable>();
   // Handle ownership plus the connection nonce prevent delivery to a
   // recycled socket. The wire data has no authority to choose the app.
   PSIBASE_SUBJECTIVE_TX
   {
      if (enabled(service))
      {
         for (auto id : handles)
         {
            auto stream = streams.get(id);
            if (!stream || stream->service != service)
               continue;
            auto socket = sockets.get(stream->socket);
            if (!socket || socket->instance != stream->connection)
               continue;
            auto message = psio::to_pssz(
                IntroMessage{.delivery = IntroDelivery{service, stream->app, streamData, data,
                                                       stream->channel}});
            psibase::socketSend(stream->socket, message, WebSocketFlags::binary);
         }
      }
   }
}

void XIntro::close(std::int32_t socket)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto                     sockets = open<IntroSocketTable>();
   auto                     present = open<IntroPresentTable>();
   auto                     rates   = open<IntroRateTable>();
   auto                     now     = nowMs();
   std::vector<IntroStream> closing;
   AccountNumber            account;
   PSIBASE_SUBJECTIVE_TX
   {
      closing.clear();
      if (auto row = sockets.get(socket))
      {
         for (auto app : row->apps)
            present.erase(std::tuple(row->account, app, socket));
         account      = row->account;
         auto streams = open<IntroStreamTable>();
         for (auto stream : streams.getIndex<1>().subindex(socket))
            closing.push_back(stream);
         for (auto& stream : closing)
            streams.remove(stream);
         sockets.remove(*row);
      }
      // An allowance that is whole again says nothing: forgotten.
      std::vector<IntroRateRow> whole;
      for (auto rate : rates.getIndex<0>())
         if (unitsAt(rate, now) >= fullUnits)
            whole.push_back(std::move(rate));
      for (const auto& rate : whole)
         rates.remove(rate);
   }
   for (auto& stream : closing)
   {
      bool installed = false;
      PSIBASE_SUBJECTIVE_TX
      {
         installed =
             Native::subjective(KvMode::read).open<CodeTable>().get(stream.service).has_value();
      }
      if (installed)
         dispatchStream(stream, account, closeStream, {});
   }
}

PSIBASE_DISPATCH(XIntro)
