#include <services/test/MarkedOutletWriter.hpp>

#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>

using namespace psibase;
using namespace TestService;

namespace
{
   HttpReply text(std::string_view body)
   {
      return HttpReply{.contentType = "text/plain", .body = {body.begin(), body.end()}};
   }

   // A put under the node-local native database, with the bytes as given
   void putRaw(std::span<const char> key, std::span<const char> value)
   {
      PSIBASE_SUBJECTIVE_TX
      {
         auto handle = proxyKvOpen(DbId::nativeSubjective, {}, KvMode::readWrite);
         kvPutRaw(handle, key, value);
      }
   }
}  // namespace

void MarkedOutletWriter::marked(MarkedBlock block)
{
   check(getSender() == AccountNumber{}, "only the node hands marked events over");
   if (!block.events.empty())
   {
      const auto& data = block.events.front().data;
      check(std::string_view(data.data(), data.size()) != "fail", "asked to fail");
   }
   PSIBASE_SUBJECTIVE_TX
   {
      auto          table = Tables{}.open<MarkedTakenTable>();
      auto          index = table.getIndex<0>();
      std::uint32_t n     = 0;
      for (auto row : index)
         n = row.n + 1;
      table.put(MarkedTakenRow{.n = n, .sender = getSender(), .block = std::move(block)});
   }
}

std::optional<HttpReply> MarkedOutletWriter::serveSys(HttpRequest req)
{
   auto path = req.path();
   if (path == "/taken")
   {
      std::vector<MarkedTakenRow> rows;
      PSIBASE_SUBJECTIVE_TX
      {
         rows.clear();
         for (auto row : Tables{}.open<MarkedTakenTable>().getIndex<0>())
            rows.push_back(std::move(row));
      }
      HttpReply reply{.contentType = "application/json"};
      psio::to_ijson(rows, reply.body);
      return reply;
   }
   if (path == "/on" || path == "/off")
   {
      PSIBASE_SUBJECTIVE_TX
      {
         Native::subjective(KvMode::readWrite)
             .open<MarkedOutletTable>()
             .put(MarkedOutletRow{.on = path == "/on"});
      }
      return text("written");
   }
   if (path == "/remove")
   {
      PSIBASE_SUBJECTIVE_TX
      {
         Native::subjective(KvMode::readWrite).open<MarkedOutletTable>().erase(std::tuple<>{});
      }
      return text("removed");
   }
   if (path == "/read")
   {
      std::optional<MarkedOutletRow> row;
      PSIBASE_SUBJECTIVE_TX
      {
         row = Native::subjective(KvMode::read).open<MarkedOutletTable>().get({});
      }
      return text(!row ? "none" : row->on ? "on" : "off");
   }
   if (path == "/misplaced")
   {
      auto             fixed = psio::to_key(markedOutletKey());
      std::vector<char> key(fixed.begin(), fixed.end());
      key.push_back(0);
      putRaw(key, psio::to_pssz(MarkedOutletRow{.on = true}));
      return text("written");
   }
   if (path == "/malformed")
   {
      // A bool is one byte that is 0 or 1
      auto fixed = psio::to_key(markedOutletKey());
      putRaw(std::vector<char>(fixed.begin(), fixed.end()), std::vector<char>{2});
      return text("written");
   }
   return {};
}

PSIBASE_DISPATCH(MarkedOutletWriter)
