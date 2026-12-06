#include <services/test/HandleKeep.hpp>

#include <psibase/dispatch.hpp>

using namespace psibase;
using namespace TestService;

namespace
{
   // The raw handle, kept across calls into the same instance. It is never
   // closed, so it survives into a later call in a different run mode.
   KvHandle g_kept = KvHandle{0};

   // The row this service writes through a kept handle. The key carries the
   // service's own prefix, so a test can read it back on DbId::writeOnly.
   auto rowKey()
   {
      return std::tuple{getReceiver(), std::uint32_t{1}};
   }
}  // namespace

std::uint32_t HandleKeep::openForWrite()
{
   auto handle = kvOpen(DbId::writeOnly, std::span<const char>{}, KvMode::write);
   g_kept      = handle;
   return static_cast<std::uint32_t>(handle);
}

void HandleKeep::putKept()
{
   kvPut(g_kept, rowKey(), std::uint32_t{777});
}

void HandleKeep::putHandle(std::uint32_t handle)
{
   kvPut(static_cast<KvHandle>(handle), rowKey(), std::uint32_t{777});
}

void HandleKeep::freshOpenWrite()
{
   kvClose(kvOpen(DbId::writeOnly, std::span<const char>{}, KvMode::write));
}

void HandleKeep::putKeptCallback()
{
   putKept();
}

void HandleKeep::idle() {}

PSIBASE_DISPATCH(HandleKeep)
