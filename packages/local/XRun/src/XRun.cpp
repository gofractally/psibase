#include <psibase/dispatch.hpp>
#include <psibase/serviceEntry.hpp>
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
   // A verify run has sender 0 and names its code by hash, and `verify`
   // alone forms one (doc/consensus/claims-build.md, H.5). Through here an
   // action has the poster's account as its sender, so no row in the mode
   // `verify` is written here: the node's root would refuse it where it is
   // run.
   check(mode != RunMode::verify, "a verify run is posted by verify");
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

std::uint64_t XRun::verify(Checksum256       transactionHash,
                           psibase::Claim    claim,
                           std::vector<char> proof,
                           MicroSeconds      maxTime,
                           MethodNumber      callback)
{
   checkAuth(getSender());
   // The entry of a claim's code is formed in one place for everything
   // written in C++ (`makeVerify`, psibase/serviceEntry.hpp): an action by
   // hash, sender 0, service 0, the claim's hash before the arguments.
   Action act   = makeVerify(transactionHash, claim, proof);
   auto   table = Native::subjective().open<RunTable>();
   RunRow row{
       .id           = 0,
       .mode         = RunMode::verify,
       .maxTime      = maxTime,
       .action       = std::move(act),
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
