#include <services/test/HandleUserDrive.hpp>

#include <psibase/dispatch.hpp>
#include <services/test/HandleUser.hpp>

using namespace psibase;
using namespace TestService;

void HandleUserDrive::variantGlobal()
{
   to<HandleUser>().withFlags(CallFlags::runModeCallback).openForWrite();
   to<HandleUser>().withFlags(CallFlags::runModeRpc).putKept();
}

void HandleUserDrive::variantPass()
{
   auto handle = to<HandleUser>().withFlags(CallFlags::runModeCallback).openForWrite();
   to<HandleUser>().withFlags(CallFlags::runModeRpc).putHandle(handle);
}

void HandleUserDrive::controlFresh()
{
   to<HandleUser>().withFlags(CallFlags::runModeRpc).freshOpenWrite();
}

void HandleUserDrive::variantPermitted()
{
   to<HandleUser>().withFlags(CallFlags::runModeCallback).openForWrite();
   to<HandleUser>().withFlags(CallFlags::runModeRpc).idle();
   to<HandleUser>().withFlags(CallFlags::runModeCallback).putKeptCallback();
}

PSIBASE_DISPATCH(HandleUserDrive)
