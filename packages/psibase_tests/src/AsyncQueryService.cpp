#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/dispatch.hpp>
#include <services/system/HttpServer.hpp>

#include <charconv>
#include <chrono>

using namespace psibase;
using namespace SystemService;

struct AsyncResponseRow
{
   std::int32_t               socket;
   HttpReply                  reply;
   std::optional<std::string> error;
};
PSIO_REFLECT(AsyncResponseRow, socket, reply, error)

using AsyncResponseTable = psibase::Table<AsyncResponseRow, &AsyncResponseRow::socket>;
PSIO_REFLECT_TYPENAME(AsyncResponseTable)

struct CounterRow
{
   std::uint32_t value;
};

PSIO_REFLECT(CounterRow, value)

using CounterTable = psibase::Table<CounterRow, SingletonKey{}>;
PSIO_REFLECT_TYPENAME(CounterTable)

struct AsyncQueryService : psibase::Service
{
   using Subjective              = psibase::SubjectiveTables<CounterTable>;
   using Session                 = psibase::SessionTables<AsyncResponseTable>;
   static constexpr auto service = psibase::AccountNumber{"as-query"};
   void                  onBlock();
   auto                  serveSys(const HttpRequest& request, std::optional<std::int32_t> socket)
       -> std::optional<HttpReply>;
};
PSIO_REFLECT(AsyncQueryService, method(onBlock), method(serveSys, request, socket))
PSIBASE_REFLECT_TABLES(AsyncQueryService, AsyncQueryService::Subjective, AsyncQueryService::Session)

void wait_until(std::chrono::steady_clock::time_point end)
{
   while (std::chrono::steady_clock::now() < end)
   {
   }
}

void wait_for(std::chrono::steady_clock::duration dur)
{
   wait_until(std::chrono::steady_clock::now() + dur);
}

// A run that loops: inside the VM nearly all of the time (the clock is a
// call into the node, made once in about four million turns), so that it
// is the engine that has to stop it. It ends by itself after `dur`: a
// node that does not stop it still gets its thread back.
void loop_for(std::chrono::steady_clock::duration dur)
{
   auto                   end   = std::chrono::steady_clock::now() + dur;
   volatile std::uint32_t turns = 0;
   do
   {
      for (std::uint32_t i = 0; i < (1u << 22); ++i)
         turns = turns + 1;
   } while (std::chrono::steady_clock::now() < end);
}

void AsyncQueryService::onBlock()
{
   std::vector<AsyncResponseRow> rows;
   PSIBASE_SUBJECTIVE_TX
   {
      rows.clear();
      auto table = open<AsyncResponseTable>();
      for (auto row : table.getIndex<0>())
      {
         table.remove(row);
         to<HttpServer>().claimReply(row.socket);
         rows.push_back(std::move(row));
         if (rows.back().error)
         {
            break;
         }
      }
   }
   for (const auto& row : rows)
   {
      if (row.error)
         abortMessage(*row.error);
      else
         to<HttpServer>().sendReply(row.socket, row.reply);
   }
}

std::pair<std::string_view, std::chrono::seconds> parseQuery(std::string_view target)
{
   auto pos = target.find('?');
   if (pos == std::string_view::npos)
      return {target, std::chrono::seconds(0)};
   auto     path      = target.substr(0, pos);
   auto     params    = target.substr(pos + 1);
   auto     delay_idx = params.find("delay=");
   unsigned value     = 0;
   if (delay_idx != std::string_view::npos)
   {
      std::from_chars(params.data() + delay_idx + 6, params.data() + params.size(), value);
   }
   return {path, std::chrono::seconds(value)};
}

std::optional<HttpReply> AsyncQueryService::serveSys(const HttpRequest&          request,
                                                     std::optional<std::int32_t> socket)
{
   check(getSender() == HttpServer::service, "Wrong sender");
   check(socket.has_value(), "Missing socket");
   auto reply =
       HttpReply{.contentType = request.contentType, .body = request.body, .headers = allowCors()};
   auto [path, delay] = parseQuery(request.target);
   if (path == "/send")
   {
      wait_for(delay);
      to<HttpServer>().sendReply(*socket, reply);
   }
   else if (path == "/abort")
   {
      wait_for(delay);
      abortMessage("test abort");
   }
   else if (path == "/loop")
   {
      loop_for(delay);
      to<HttpServer>().sendReply(*socket, reply);
   }
   else if (path == "/send_async")
   {
      auto table = open<AsyncResponseTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         table.put({.socket = *socket, .reply = reply});
         to<HttpServer>().deferReply(*socket);
      }
      wait_for(delay);
   }
   else if (path == "/send_and_abort_async")
   {
      auto table = open<AsyncResponseTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         table.put({.socket = *socket, .error = "test send and abort async"});
         to<HttpServer>().deferReply(*socket);
      }
      wait_for(delay);
   }
   else if (path == "/send_and_abort")
   {
      wait_for(delay);
      to<HttpServer>().sendReply(*socket, reply);
      abortMessage("test send and abort");
   }
   else if (path == "/send_async_and_abort")
   {
      auto table = open<AsyncResponseTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         table.put({.socket = *socket, .reply = reply});
         to<HttpServer>().deferReply(*socket);
      }
      wait_for(delay);
      abortMessage("test send async and abort");
   }
   else if (path == "/send_with_contention")
   {
      auto table = Subjective{}.open<CounterTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         auto row = table.get({}).value_or(CounterRow{0});
         ++row.value;
         table.put(row);
         wait_for(delay);
      }
      to<HttpServer>().sendReply(*socket, reply);
   }
   else if (path == "/send_async_with_contention")
   {
      auto table = open<AsyncResponseTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         table.put({.socket = *socket, .reply = reply});
         to<HttpServer>().deferReply(*socket);
         wait_for(delay);
      }
   }
   return {};
}

PSIBASE_DISPATCH(AsyncQueryService)
