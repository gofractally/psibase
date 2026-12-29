#include <psibase/dispatch.hpp>
#include <services/local/XRun.hpp>
#include <services/system/RTransact.hpp>
#include <services/user/Nop.hpp>

using namespace psibase;
using namespace LocalService;
using namespace SystemService;
using namespace UserService;

namespace
{
   void checkAuth(AccountNumber sender)
   {
      // Temporary check. Permissions should be managed by XSetCode
      // when it exists.
      if (sender != RTransact::service)
         abortMessage(sender.str() + " is not allowed to post async actions");
   }
}  // namespace

std::uint64_t XRun::post(RunMode mode, Action action, MicroSeconds maxTime, MethodNumber callback)
{
   checkAuth(getSender());
   // The code of a claim is run for a transaction, under the budget the
   // transaction states, and `verify` alone posts that
   // (doc/consensus/claims-build.md, 4.5 and H.5). So no row in the mode
   // `verify` is written here (a run of one claim's code by itself, held
   // to no transaction's budget; through here its action would have the
   // poster's account as its sender besides, and the node's root would
   // refuse it where it is run), and none in the mode `verifyTransaction`
   // (whose row holds a transaction and no action).
   check(mode != RunMode::verify && mode != RunMode::verifyTransaction,
         "a verify run is posted by verify");
   check(action.sender == getSender(), "Wrong sender");
   auto   table = Native::subjective().open<RunTable>();
   RunRow row{
       .id           = 0,
       .mode         = mode,
       .maxTime      = maxTime,
       .action       = std::move(action),
       .continuation = {.service = getSender(), .method = callback},
   };
   if (auto prev = table.last())
      row.id = prev->id + 1;
   table.put(row);
   return row.id;
}

std::uint64_t XRun::postFor(AccountNumber account,
                            RunMode       mode,
                            Action        action,
                            MicroSeconds  maxTime,
                            MethodNumber  callback)
{
   // Who may point a run's cost at an account: whoever may post (post
   // checks it, for the same sender). Native refuses the row below from
   // any code but this service's.
   auto id = post(mode, std::move(action), maxTime, callback);
   // Consumed by native: it sets the origin of run `id`, whose row post
   // has just written, and aborts if the account is not one.
   Native::session().open<RunOriginTable>().put(RunOriginRow{id, account});
   return id;
}

std::uint64_t XRun::verify(psio::pssz_view<SignedTransaction> transaction,
                           MicroSeconds                       maxTime,
                           MethodNumber                       callback)
{
   checkAuth(getSender());
   // ONE ROW FOR THE TRANSACTION, which holds it as it was pushed: the
   // node checks all its claims under the budget it states, by the rule
   // it holds the transaction to in a block (psibase/nativeTables.hpp,
   // RunMode::verifyTransaction). Nothing of that rule is asked here, and
   // no action is formed for a claim: the row's action is not run.
   auto   packed = psio::bytes(transaction);
   auto   table  = Native::subjective().open<RunTable>();
   RunRow row{
       .id           = 0,
       .mode         = RunMode::verifyTransaction,
       .maxTime      = maxTime,
       .action       = {.rawData = {packed.begin(), packed.end()}},
       .continuation = {.service = getSender(), .method = callback},
   };
   if (auto prev = table.last())
      row.id = prev->id + 1;

   table.put(row);

   return row.id;
}

void XRun::cancel(std::uint64_t id, MethodNumber callback)
{
   checkAuth(getSender());
   auto table = Native::subjective().open<RunTable>();
   {
      auto row = table.get(id);
      // A run whose continuation failed for good was removed by the node
      // (BlockContext::callRun): there is nothing left to cancel, and
      // putting a row back would run its continuation after all.
      if (!row)
         return;
      check(row->continuation.service == getSender(), "A service can only cancel its own runs");
   }

   RunRow row{
       .id           = id,
       .mode         = RunMode::rpc,
       .maxTime      = MicroSeconds{0},
       .action       = {.sender = getSender(), .service = Nop::service},
       .continuation = {.service = getSender(), .method = callback},
   };
   table.put(row);
}

void XRun::finish(std::uint64_t id)
{
   checkAuth(getSender());
   auto table = Native::subjective().open<RunTable>();
   auto row   = table.get(id);
   check(row && row->continuation.service == getSender(), "A service can only finish its own runs");
   table.remove(*row);
}

PSIBASE_DISPATCH(XRun)
