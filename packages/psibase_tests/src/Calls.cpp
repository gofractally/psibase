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
      // A call that names a run mode asks the node for it wherever it is
      // made: inside a call that is already in another run mode the node
      // refuses ("Can only change run mode in a transaction").
      auto flags = child.mode == "rpc"        ? CallFlags::runModeRpc
                   : child.mode == "callback" ? CallFlags::runModeCallback
                                              : CallFlags::none;
      check(flags != CallFlags::none || child.mode.empty(), "unknown mode: " + child.mode);
      Action action{.sender  = getReceiver(),
                    .service = child.service,
                    .method  = MethodNumber{"run"},
                    .rawData = psio::to_pssz(std::tuple(child, rpc || flags != CallFlags::none))};
      call(action, flags);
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

void Calls::requireWrites(std::uint32_t expected)
{
   auto row = Tables{getReceiver()}.open<CallsTable>().get({}).value_or(CallsRow{});
   check(row.count == expected, "writes=" + std::to_string(row.count));
}

PSIBASE_DISPATCH(Calls)
