#include <services/local/XHistory.hpp>

#include <psibase/dispatch.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XHttp.hpp>

using namespace psibase;
using namespace LocalService;

namespace
{
   // Removes what is stored for blocks after `blockNum`. Inside a section.
   std::uint64_t removeAfter(HistoryEventTable& events, HistoryOfReaderTable& byReader,
                             std::uint32_t blockNum)
   {
      std::vector<HistoryEvent> gone;
      auto                      index = events.getIndex<0>();
      for (auto it = index.lower_bound(std::tuple{blockNum + 1, std::uint32_t{0}});
           it != index.end(); ++it)
         gone.push_back(*it);
      for (const auto& e : gone)
      {
         if (e.isPublic)
            byReader.erase(std::tuple{AccountNumber{}, e.service, e.blockNum, e.index});
         for (auto reader : e.readers)
            byReader.erase(std::tuple{reader, e.service, e.blockNum, e.index});
         events.remove(e);
      }
      return gone.size();
   }

   // Query parameters arrive as text
   struct EventsQuery
   {
      std::string after;
      std::string limit;
      PSIO_REFLECT(EventsQuery, after, limit)
   };

   std::uint32_t number(const std::string& text, std::uint32_t otherwise)
   {
      if (text.empty())
         return otherwise;
      std::uint64_t value = 0;
      for (unsigned char c : text)
      {
         check(c >= '0' && c <= '9' && value < 0x10000000, "Not a number");
         value = value * 10 + (c - '0');
      }
      return static_cast<std::uint32_t>(value);
   }
}  // namespace

void XHistory::onEvents(EventConsumerMessage message)
{
   check(getSender() == AccountNumber{}, "Wrong sender");
   PSIBASE_SUBJECTIVE_TX
   {
      auto events   = open<HistoryEventTable>();
      auto byReader = open<HistoryOfReaderTable>();
      auto statuses = open<HistoryStatusTable>();
      auto status   = statuses.get({}).value_or(HistoryStatus{});

      if (auto block = std::get_if<ConsumerBlock>(&message))
      {
         // A block at or below what is stored replaces it: the node says
         // what the chain is, and is not asked twice.
         if (status.blockNum >= block->blockNum && block->blockNum > 0)
            status.events -= removeAfter(events, byReader, block->blockNum - 1);
         std::uint32_t index = 0;
         for (const auto& packed : block->events)
         {
            // The node checked it; this is the node's own data
            auto         event = psio::from_pssz<UiEvent>(psio::trusted{packed});
            auto         body  = event.body.decode();
            HistoryEvent row{.blockNum = block->blockNum,
                             .index    = index++,
                             .service  = body.service,
                             .type     = body.type,
                             .data     = std::move(body.data)};
            if (auto readers = std::get_if<EventReaders>(&event.audience))
               row.readers = std::move(readers->accounts);
            else
               // Any other key is a group, which nobody can read yet
               row.isPublic = std::get<EventKey>(event.audience).isPublic();
            if (row.isPublic)
               byReader.put({AccountNumber{}, row.service, row.blockNum, row.index});
            for (auto reader : row.readers)
               byReader.put({reader, row.service, row.blockNum, row.index});
            events.put(row);
         }
         status.blockNum = block->blockNum;
         status.blockId  = block->blockId;
         status.events += index;
      }
      else if (auto head = std::get_if<ConsumerHead>(&message))
      {
         status.events -= removeAfter(events, byReader, head->blockNum);
         status.blockNum = head->blockNum;
         status.blockId  = head->blockId;
      }
      else if (auto missed = std::get_if<ConsumerMissed>(&message))
      {
         if (status.missedAfter == 0 || missed->after < status.missedAfter)
            status.missedAfter = missed->after;
      }
      statuses.put(status);
   }
}

auto XHistory::serveSys(HttpRequest request, std::optional<std::int32_t> socket)
    -> std::optional<HttpReply>
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto target = request.path();
   if (target != "/status" && target != "/events")
      return std::nullopt;
   // Every event with who may read it: the operator only
   if (auto denied = to<XAdmin>().checkAuth(request, socket))
      return denied;
   if (request.method != "GET")
      return HttpReply::methodNotAllowed(request);

   HttpReply reply{.contentType = "application/json"};
   if (target == "/status")
   {
      HistoryStatus status;
      PSIBASE_SUBJECTIVE_TX
      {
         status = open<HistoryStatusTable>().get({}).value_or(HistoryStatus{});
      }
      psio::to_ijson(status, reply.body);
      return reply;
   }
   auto                      query = request.query<EventsQuery>();
   const auto                after = number(query.after, 0);
   const auto                limit = std::min<std::uint32_t>(number(query.limit, 100), 1000);
   std::vector<HistoryEvent> result;
   PSIBASE_SUBJECTIVE_TX
   {
      result.clear();
      auto index = open<HistoryEventTable>().getIndex<0>();
      for (auto it = index.lower_bound(std::tuple{after + 1, std::uint32_t{0}});
           it != index.end() && result.size() < limit; ++it)
         result.push_back(*it);
   }
   psio::to_ijson(result, reply.body);
   return reply;
}

PSIBASE_DISPATCH(XHistory)
