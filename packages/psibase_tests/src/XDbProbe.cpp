#include <services/test/XDbProbe.hpp>

#include <psibase/dispatch.hpp>
#include <services/system/Transact.hpp>

using namespace psibase;
using namespace TestService;

namespace
{
   // The db service for node-local tables is a local service: it is there
   // for a request or a callback, and for a transaction only in a call it
   // makes in that mode.
   bool isRpc()
   {
      return !to<SystemService::Transact>().isTransaction();
   }
}  // namespace

void XDbProbe::openWrite()
{
   if (!isRpc())
      return recurse().withFlags(CallFlags::runModeRpc).openWrite();
   Tables{}.open<XDbProbeTable>();
}

void XDbProbe::openNative()
{
   if (!isRpc())
      return recurse().withFlags(CallFlags::runModeRpc).openNative();
   Native::subjective(KvMode::read).open<CodeTable>();
}

void XDbProbe::install(CodeRow row)
{
   PSIBASE_SUBJECTIVE_TX
   {
      Native::subjective(KvMode::readWrite).open<CodeTable>().put(row);
   }
}

void XDbProbe::writeInstallNative(AccountNumber installer, CodeRow row)
{
   Tables{}.open<XDbProbeTable>();
   Actor<XDbProbe>{getReceiver(), installer}.install(row);
   Native::subjective(KvMode::read).open<CodeTable>();
}

std::optional<HttpReply> XDbProbe::serveSys(HttpRequest req)
{
   // A request runs in the mode the db service is there for
   if (req.target == "/write")
   {
      Tables{}.open<XDbProbeTable>();
   }
   else if (req.target == "/native")
   {
      Native::subjective(KvMode::read).open<CodeTable>();
   }
   else
   {
      auto [installer, row] = psio::from_pssz<std::tuple<AccountNumber, CodeRow>>(req.body);
      writeInstallNative(installer, row);
   }
   return HttpReply{.headers = allowCors()};
}

PSIBASE_DISPATCH(XDbProbe)
