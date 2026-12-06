#include <services/test/HandleUser.hpp>

#include <psibase/dispatch.hpp>
#include <services/system/Db.hpp>

using namespace psibase;
using namespace TestService;

namespace
{
   // The handle the db service granted, moved into a static so its
   // destructor (which would kvClose) never runs during the transaction.
   // This keeps the raw handle open across the dispatch that obtained it,
   // bypassing the table library's per-dispatch handle cache.
   UniqueKvHandle g_kept;

   // The row written through the kept handle. The handle's prefix is this
   // service's own account, so the full key is {service, 1}.
   auto rowKey()
   {
      return std::uint32_t{1};
   }
}  // namespace

std::uint32_t HandleUser::openForWrite()
{
   auto prefix = psio::to_key(getReceiver());
   g_kept      = to<SystemService::Db>().open(DbId::writeOnly, std::span<const char>{prefix},
                                              KvMode::write);
   return static_cast<std::uint32_t>(static_cast<KvHandle>(g_kept));
}

void HandleUser::putKept()
{
   kvPut(static_cast<KvHandle>(g_kept), rowKey(), std::uint32_t{777});
}

void HandleUser::putHandle(std::uint32_t handle)
{
   kvPut(static_cast<KvHandle>(handle), rowKey(), std::uint32_t{777});
}

void HandleUser::freshOpenWrite()
{
   // The returned handle is discarded; the open itself must fail in rpc mode.
   auto prefix = psio::to_key(getReceiver());
   to<SystemService::Db>().open(DbId::writeOnly, std::span<const char>{prefix}, KvMode::write);
}

void HandleUser::putKeptCallback()
{
   putKept();
}

void HandleUser::idle() {}

PSIBASE_DISPATCH(HandleUser)
