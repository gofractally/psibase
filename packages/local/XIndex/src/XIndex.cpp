#include <services/local/XIndex.hpp>

#include <psibase/UiEvent.hpp>
#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <services/local/XDb.hpp>
#include <services/user/Events.hpp>

#include <cstring>
#include <vector>

using namespace psibase;
using namespace LocalService;
using UserService::Events;
using UserService::IndexedEvent;

namespace
{
   constexpr std::uint32_t finished  = 0xffffffff;
   constexpr std::uint32_t abandoned = 0xfffffffe;
   constexpr std::uint32_t restart   = 0xfffffffd;

   // The service that stores and indexes is the chain's. Until a chain has
   // it (the block that installs it), nothing can be kept.
   bool chainStoresEvents()
   {
      auto mode   = KvMode::read;
      auto prefix = std::span<const char>();
      auto native = Native::Tables{to<XDb>().open(DbId::native, prefix, mode), mode};
      return native.open<CodeTable>().get(Events::service).has_value();
   }
}  // namespace

void XIndex::run(std::uint32_t blockNum)
{
   check(getSender() == AccountNumber{}, "Wrong sender");
   // Reserved before it is registered, and not let go of: the chain thread
   // writes here until this call returns.
   std::vector<char> region(regionBytes);
   raw::eventsRegion(region.data(), regionBytes);

   const bool    stores   = chainStoresEvents();
   std::uint32_t consumed = 0;  // of the region
   std::uint32_t stored   = 0;  // history events of the block so far
   for (;;)
   {
      auto upTo = raw::eventsWait(region.data(), regionBytes, consumed);
      if (upTo == finished || upTo == abandoned)
         return;
      if (upTo == restart)
      {
         consumed = 0;
         continue;
      }
      // Records [u32 size][u64 service][packed UiEvent], read in place
      std::vector<IndexedEvent> batch;
      while (consumed < upTo)
      {
         std::uint32_t size;
         std::uint64_t service;
         std::memcpy(&size, region.data() + consumed, 4);
         std::memcpy(&service, region.data() + consumed + 4, 8);
         std::span<const char> bytes{region.data() + consumed + 12, size};
         consumed += 12 + size;
         // The emitting service wrote these bytes; nothing has looked at
         // them yet
         auto event = psio::validated_pssz_view<UiEvent>(bytes);
         if (!event)
            continue;
         auto data = event->body()->data().unpack();
         // An event that is to be stored names itself: the method number
         // its schema knows it by, in front of its arguments
         if (data.size() < 8)
            continue;
         std::uint64_t name;
         std::memcpy(&name, data.data(), 8);
         batch.push_back(IndexedEvent{.service = AccountNumber{service},
                                      .type    = MethodNumber{name},
                                      .data    = {data.begin() + 8, data.end()}});
      }
      if (!batch.empty() && stores)
      {
         const auto count = static_cast<std::uint32_t>(batch.size());
         to<Events>().deliver(blockNum, stored, std::move(batch));
         stored += count;
      }
   }
}

PSIBASE_DISPATCH(XIndex)
