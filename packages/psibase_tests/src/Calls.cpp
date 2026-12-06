#include <services/test/Calls.hpp>

#include <psibase/dispatch.hpp>

using namespace psibase;
using namespace TestService;

void Calls::run(CallNode node, bool rpc)
{
   check(node.service == getReceiver(), "the node names another service");
   // (a service may be called again from inside its own call)
   auto _ = recurse();
   for (const auto& child : node.calls)
   {
      bool   startsRpc = !rpc && child.mode == "rpc";
      Action action{.sender  = getReceiver(),
                    .service = child.service,
                    .method  = MethodNumber{"run"},
                    .rawData = psio::to_pssz(std::tuple(child, rpc || startsRpc))};
      call(action, startsRpc ? CallFlags::runModeRpc : CallFlags::none);
   }
   if (node.write && !rpc)
   {
      auto table = Tables{getReceiver()}.open<CallsTable>();
      auto row   = table.get({}).value_or(CallsRow{});
      ++row.count;
      table.put(row);
   }
   if (node.abort)
      abortMessage("stop");
}

PSIBASE_DISPATCH(Calls)
