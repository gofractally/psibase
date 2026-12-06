#include <services/test/HandleDrive.hpp>

#include <psibase/dispatch.hpp>
#include <services/test/HandleKeep.hpp>

using namespace psibase;
using namespace TestService;

void HandleDrive::variantGlobal()
{
   // Callback mode: HandleKeep opens writeOnly for write and keeps the handle.
   to<HandleKeep>().withFlags(CallFlags::runModeCallback).openForWrite();
   // Rpc mode: HandleKeep writes through the handle it kept in its global.
   to<HandleKeep>().withFlags(CallFlags::runModeRpc).putKept();
}

void HandleDrive::variantPass()
{
   // Callback mode: get the raw handle number back here.
   auto handle = to<HandleKeep>().withFlags(CallFlags::runModeCallback).openForWrite();
   // Rpc mode: hand the number back and write through it.
   to<HandleKeep>().withFlags(CallFlags::runModeRpc).putHandle(handle);
}

void HandleDrive::controlFresh()
{
   to<HandleKeep>().withFlags(CallFlags::runModeRpc).freshOpenWrite();
}

void HandleDrive::variantPermitted()
{
   to<HandleKeep>().withFlags(CallFlags::runModeCallback).openForWrite();
   to<HandleKeep>().withFlags(CallFlags::runModeRpc).idle();
   to<HandleKeep>().withFlags(CallFlags::runModeCallback).putKeptCallback();
}

void HandleDrive::sequence(std::vector<ModeCall> calls)
{
   for (auto& c : calls)
   {
      Action action{.sender  = getReceiver(),
                    .service = c.service,
                    .method  = c.method,
                    .rawData = std::move(c.data)};
      call(action, static_cast<CallFlags>(c.mode));
   }
}

PSIBASE_DISPATCH(HandleDrive)
