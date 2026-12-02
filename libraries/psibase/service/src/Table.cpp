#include <psibase/Table.hpp>

#include <services/local/XDb.hpp>
#include <services/system/Db.hpp>

#include <cstring>

using namespace psibase;

namespace
{
   UniqueKvHandle openThroughService(DbId db, std::span<const char> prefix, KvMode mode)
   {
      if (db < DbId::beginIndependent)
      {
         return UniqueKvHandle{to<SystemService::Db>().open(db, prefix, mode)};
      }
      else
      {
         return UniqueKvHandle{to<LocalService::XDb>().open(db, prefix, mode)};
      }
   }

   // The handles the db service granted during the current action dispatch
   // (gofractally/psibase#2366). A table object never holds one of these:
   // proxyKvOpen hands out a handle derived from it (kvOpenAt, empty
   // prefix, same mode), which the table owns and closes as before. So an
   // entry can be closed or replaced at any time without anyone being left
   // with a closed handle.
   //
   // Every entry is one more open handle of this service, beside the ones
   // its tables hold, and the node allows WasmConfigRow::maxHandles (64) at
   // once. The bound leaves 47 to the service (one entry more is open
   // for a moment while the oldest is being replaced, which is what
   // happens when all entries are in use).
   constexpr std::uint32_t maxKeptHandles = 16;

   struct KeptHandle
   {
      UniqueKvHandle    handle;
      DbId              db;
      KvMode            mode;
      std::vector<char> prefix;
   };

   // Zero-initialized: no constructor runs and nothing is added to the
   // data of the service. The array is allocated by the first open inside
   // a dispatch and reused for the life of the instance.
   KeptHandle*   kept      = nullptr;
   std::uint32_t keptCount = 0;
   std::uint32_t keptNext  = 0;
   // The same instance (one linear memory, one set of native handles)
   // runs every call to a service within a transaction context, including
   // a recursive one. A dispatch that aborts leaves this above zero; that
   // instance is never entered again (the transaction context fails, or
   // its callers may not call anything further).
   std::uint32_t dispatchDepth = 0;
}  // namespace

void psibase::proxyKvOpenEnter()
{
   ++dispatchDepth;
}

void psibase::proxyKvOpenLeave()
{
   if (--dispatchDepth == 0)
   {
      for (std::uint32_t i = 0; i < keptCount; ++i)
      {
         kept[i].handle = UniqueKvHandle{};
         kept[i].prefix = std::vector<char>{};
      }
      keptCount = 0;
      keptNext  = 0;
   }
}

UniqueKvHandle psibase::proxyKvOpen(DbId db, std::span<const char> prefix, KvMode mode)
{
   if (dispatchDepth == 0)
      return openThroughService(db, prefix, mode);

   for (std::uint32_t i = 0; i < keptCount; ++i)
   {
      auto& entry = kept[i];
      if (entry.db == db && entry.mode == mode && entry.prefix.size() == prefix.size() &&
          (prefix.empty() || std::memcmp(entry.prefix.data(), prefix.data(), prefix.size()) == 0))
      {
         return UniqueKvHandle{kvOpen(entry.handle, {}, mode)};
      }
   }

   auto handle = openThroughService(db, prefix, mode);
   if (!kept)
      kept = new KeptHandle[maxKeptHandles];
   std::uint32_t pos;
   if (keptCount < maxKeptHandles)
   {
      pos = keptCount++;
   }
   else
   {
      pos      = keptNext;
      keptNext = (keptNext + 1) % maxKeptHandles;
   }
   // Assigning closes the handle that was here
   kept[pos].handle = std::move(handle);
   kept[pos].db     = db;
   kept[pos].mode   = mode;
   kept[pos].prefix.assign(prefix.begin(), prefix.end());
   return UniqueKvHandle{kvOpen(kept[pos].handle, {}, mode)};
}
