#pragma once

#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

namespace LocalService
{
   // The XRun service manages asynchronous execution
   struct XRun : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-run"};
      // Schedules an action for execution and returns the run id. The sender
      // of the action must be the sender of post. The callback will be passed
      // the run id and a TransactionTrace and MUST call finish.
      //
      // The action SHOULD be idempotent, as it may be run more than once.
      //
      // Not in the modes `verify` and `verifyTransaction`: those are
      // refused here and in postFor ("a verify run is posted by verify").
      // The code of a claim is run for a transaction, under the budget the
      // transaction states, and `verify`, below, alone posts that.
      std::uint64_t post(psibase::RunMode      mode,
                         psibase::Action       action,
                         psibase::MicroSeconds maxTime,
                         psibase::MethodNumber callback);
      // post, for an account: the run, its callback and the runs they post
      // are charged to `account` by the node's usage meter instead of to
      // whoever is executing now. For a caller that acts later on what an
      // account asked for (a timer callback has no identity of its own, so
      // what it posts is the node's). `account` must be the account the
      // caller authenticated when it took the request, never a name read
      // from the request. Aborts if `account` is not a valid account name.
      //
      // Native takes the row that says so from this service's code only.
      std::uint64_t postFor(psibase::AccountNumber account,
                            psibase::RunMode       mode,
                            psibase::Action        action,
                            psibase::MicroSeconds  maxTime,
                            psibase::MethodNumber  callback);
      // Schedules the check of all the claims of a pushed transaction and
      // returns the run id: ONE run for the transaction, in the mode
      // `verifyTransaction`, whose row holds the transaction as it was
      // pushed. The node checks the claims itself, under the budget the
      // transaction states (psibase/nativeTables.hpp, RunMode): this
      // service forms no action for a claim, counts no claim and adds up
      // no run. `maxTime` is the limit of each claim's run.
      //
      // The callback will be passed the run id, a TransactionTrace and a
      // token, and MUST call finish. A transaction that was refused has
      // the refusal's words in the trace. The token is the node's (the
      // tokens of the claims' runs): kept as it is and handed back to the
      // node where it asks (`preverifyTransaction`).
      std::uint64_t verify(psio::pssz_view<psibase::SignedTransaction> transaction,
                           psibase::MicroSeconds                       maxTime,
                           psibase::MethodNumber                       callback);
      // Cancels a pending execution. Cancellation is asynchronous
      // and may have no effect if the execution has already started.
      // After a call to cancel, any of the following combinations are possible:
      // - original action, original callback
      // - original action, cancel callback
      // - nop, cancel callback
      void cancel(std::uint64_t id, psibase::MethodNumber callback);
      // This MUST called by the callback, and MUST NOT be called by anthing else.
      void finish(std::uint64_t id);
   };
   PSIO_REFLECT(XRun,
                method(post, mode, action, maxTime, callback),
                method(postFor, account, mode, action, maxTime, callback),
                method(verify, transaction, maxTime, callback),
                method(cancel, id, callback),
                method(finish, id))
}  // namespace LocalService
