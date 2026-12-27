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
   // once, the two a service starts with included (proxyKvOpen, below): 62
   // beside them. The bound leaves 45 to the service: those 62, less these
   // sixteen, less one entry more that is open for a moment while the
   // oldest is being replaced (which is what happens when all entries are
   // in use).
   //
   // An open that one of the two handles a service starts with answers is
   // never an entry here: it is not asked of the db service.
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
   // THE TWO HANDLES A SERVICE STARTS WITH (gofractally/psibase#3406;
   // Table.hpp, startingHandle). An open that one of the two answers is
   // not asked of the db service: the caller gets a handle derived from
   // that one (kvOpenAt, the rest of the prefix, the mode of the open),
   // inside a dispatch and outside one. So the tables of a service cost no
   // call between services, and none of the entries above. This is the
   // rule of the Rust service library, in its order
   // (rust/psibase_service/src/lib.rs, psibase_proxy_kv_open_impl).
   //
   // The two are never closed (the node refuses it, and the refusal ends
   // the transaction): only the handle derived from one is put into the
   // closing type.
   //
   // The service's account is the one an entry of the instance stored
   // (dispatch, or a service's own entry). Before the first of them it is
   // not known and reads as account 0, which is no service's: the db
   // service is asked then, as for every open the two do not answer. That
   // call names sender 0, and the node refuses a call as another sender
   // to a service that is not privileged: so the open fails there, as it
   // did before this rule.
   if (auto own = getReceiver(); own.value != 0)
   {
      if (auto starting = startingHandle(own, db, mode, prefix))
         return UniqueKvHandle{kvOpen(starting->handle, prefix.subspan(starting->held), mode)};
   }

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
