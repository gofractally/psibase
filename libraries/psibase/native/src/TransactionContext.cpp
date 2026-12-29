#include <exception>
#include <psibase/TransactionContext.hpp>
#include <psibase/chainLimits.hpp>

#include <condition_variable>
#include <mutex>
#include <optional>
#include <psibase/ActionContext.hpp>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/finally.hpp>
#include <psizam/detail/execution_context.hpp>
#include <thread>
#include <chrono>
#include <cstdio>
#include <csignal>
#include <cstdlib>
#include <ctime>
#include <boost/container/flat_set.hpp>
#include <map>
#include <string>
#include <utility>
#include <vector>

// Optional call profile: with PSIBASE_CALL_PROFILE set, the time spent in each
// service (excluding the services it calls) and in setting up execution
// contexts is accumulated and printed when the process exits.
namespace
{
   struct CallProfile
   {
      struct Entry
      {
         std::uint64_t calls = 0, exclusive = 0, contexts = 0, contextTime = 0;
      };
      static bool enabled()
      {
         static const bool on = std::getenv("PSIBASE_CALL_PROFILE") != nullptr;
         static const int  hooked = on ? (std::signal(SIGUSR1, [](int) { flush() = 1; }), 0) : 0;
         (void)hooked;
         return on;
      }
      // Set by SIGUSR1: print and clear the table at the next top-level call.
      static volatile std::sig_atomic_t& flush()
      {
         static volatile std::sig_atomic_t f = 0;
         return f;
      }
      static std::mutex& mutex()
      {
         static std::mutex m;
         return m;
      }
      static std::map<psibase::AccountNumber, Entry>& table()
      {
         static std::map<psibase::AccountNumber, Entry> t;
         static const int registered = (std::atexit(&CallProfile::dump), 0);
         (void)registered;
         return t;
      }
      static std::uint64_t now()
      {
         return std::chrono::duration_cast<std::chrono::nanoseconds>(
                    std::chrono::steady_clock::now().time_since_epoch())
             .count();
      }
      static void dump()
      {
         std::uint64_t total = 0, calls = 0, ctx = 0, ctxTime = 0;
         for (auto& [k, e] : table())
            total += e.exclusive, calls += e.calls, ctx += e.contexts, ctxTime += e.contextTime;
         std::fprintf(stderr, "CALLPROFILE total_ms=%.1f calls=%llu contexts=%llu context_ms=%.1f\n",
                      total / 1e6, (unsigned long long)calls, (unsigned long long)ctx, ctxTime / 1e6);
         for (auto& [k, e] : table())
            std::fprintf(stderr,
                         "CALLPROFILE service=%s calls=%llu exclusive_ms=%.1f contexts=%llu "
                         "context_ms=%.1f\n",
                         k.str().c_str(), (unsigned long long)e.calls, e.exclusive / 1e6,
                         (unsigned long long)e.contexts, e.contextTime / 1e6);
      }
      struct Scope
      {
         static inline thread_local Scope* current = nullptr;
         psibase::AccountNumber service;
         Scope*                 parent = nullptr;
         std::uint64_t          start = 0, child = 0, ctx = 0;
         bool                   created = false, on;
         explicit Scope(psibase::AccountNumber service) : service(service), on(enabled())
         {
            if (on)
            {
               parent  = current;
               current = this;
               start   = now();
            }
         }
         ~Scope()
         {
            if (!on)
               return;
            auto elapsed = now() - start;
            current      = parent;
            if (parent)
               parent->child += elapsed;
            std::lock_guard l{mutex()};
            auto&           e = table()[service];
            ++e.calls;
            e.exclusive += elapsed - child - ctx;
            e.contexts += created;
            e.contextTime += ctx;
            if (!parent && flush())
            {
               flush() = 0;
               dump();
               table().clear();
            }
         }
      };
   };
}  // namespace

namespace psibase
{
   namespace
   {
      // How many codes an execution under a row of limits may enter: the
      // row's number, and no more than every node can honour.
      std::uint32_t codeLimitOf(const WasmConfigRow& limits)
      {
         return std::min(limits.numExecutionMemories, WasmConfigRow::maxExecutionMemories);
      }
      // Whether an execution that has counted `counted` codes and may
      // enter `limit` has room for one it has not counted.
      bool hasRoom(std::size_t counted, std::uint32_t limit)
      {
         return counted < limit;
      }
      // What a count with no room refuses with (3.2's words)
      constexpr std::string_view noRoomForCode = "exceeded maximum number of running services";
   }  // namespace

   // B2b (doc/consensus/claims-build.md, 4.3). The check of a claim is an
   // execution of its own whose count starts at nothing
   // (startServiceCount), and the code the claim names is the first it
   // counts (countCall): this is that count's question, of that first
   // code, by the same two functions. Limits with room for no code refuse
   // it, whatever the code is.
   void checkRoomForClaimedCode(const WasmConfigRow& limits)
   {
      check(hasRoom(0, codeLimitOf(limits)), Cause::node, noRoomForCode);
   }

   template <typename T>
   struct ScopedAtomic
   {
      ScopedAtomic(std::atomic<T>& value) : location(value), saved(value.load()) {}
      ~ScopedAtomic() { location.store(saved); }
      std::atomic<T>& location;
      T               saved;
   };

   // What a transaction's context knows of aborts (TransactionContext.hpp:
   // serviceAbort, abortError, aborting, firstAbort), set aside for a run
   // whose failure the node drops: a call in the callback mode on a node
   // that applies a block (execCalledAction with flags, below;
   // doc/consensus/host-api.md, section 4; gofractally/psibase#3326).
   //
   // While this lives the context has none of the four, as when its
   // transaction began: the run begins with no abort. When it is destroyed
   // the context has again what it had before, and whatever the run left of
   // them is gone with the run. That is on every way out of the scope: the
   // run returned, it failed, or what handles its failure threw.
   //
   // The Rust node's twin is take_abort_marks and put_back_abort_marks in
   // rust/node/psinode-native/src/transaction_context.rs.
   struct AbortMarksAside
   {
      explicit AbortMarksAside(TransactionContext& tc)
          : context(tc),
            serviceAbort(std::exchange(tc.serviceAbort, false)),
            abortError(std::exchange(tc.abortError, {})),
            aborting(std::exchange(tc.aborting, false)),
            firstAbort(std::exchange(tc.firstAbort, std::nullopt))
      {
      }
      ~AbortMarksAside()
      {
         context.serviceAbort = serviceAbort;
         context.abortError   = std::move(abortError);
         context.aborting     = aborting;
         context.firstAbort   = std::move(firstAbort);
      }
      AbortMarksAside(const AbortMarksAside&)            = delete;
      AbortMarksAside& operator=(const AbortMarksAside&) = delete;

      TransactionContext&        context;
      bool                       serviceAbort;
      std::vector<char>          abortError;
      bool                       aborting;
      std::optional<std::string> firstAbort;
   };

   struct TransactionContextImpl
   {
      explicit TransactionContextImpl(SystemContext& context)
          : vmTimedOut(psizam::detail::timed_run_has_timed_out),
            vmTimedOutBefore(vmTimedOut.load()),
            watchdog(std::in_place, *context.watchdogManager, [this] { asyncTimeout(); })
      {
      }
      ~TransactionContextImpl() noexcept
      {
         // Removing the watchdog waits for an in-flight manager callback.
         // Do this before taking mutex: the callback takes manager -> Tx.
         watchdog.reset();
         std::lock_guard guard{mutex};
         altExecContexts.clear();
         executionContexts.clear();
         asideAltExecContexts.clear();
         asideExecutionContexts.clear();
         // The watchdog marks this thread's VM as timed out, and each entry point
         // restores the mark when it returns. But a timeout can be reported
         // synchronously (a storage call notices the spent budget) before the
         // watchdog thread fires: the entry point has then already returned, and
         // the late callback would leave the mark set for whatever runs next on
         // this thread. No callback can arrive after the reset above.
         if (timedOut)
            vmTimedOut.store(vmTimedOutBefore);
      }
      void clearAltExecutionContexts()
      {
         std::lock_guard guard{mutex};
         altExecContexts.clear();
         if (timedOut)
            throw TimeoutException{};
      }
      void asyncTimeout();

      WasmConfigRow wasmConfig;

      // mutex protects timedOut and lookup/insertion/clear in both context maps.
      std::mutex                                mutex    = {};
      bool                                      timedOut = false;
      std::atomic<bool>&                        vmTimedOut;
      const bool                                vmTimedOutBefore;
      psizam::detail::stack_manager             altStack;
      // (kept under what names the code: an account or a hash, Named)
      std::map<Named, ExecutionContext> executionContexts = {};
      // alt execution contexts are used when executing in a different
      // run mode. They are always run in a subjective mode, and
      // may be reset when not currently executing.
      bool                                      altMode         = false;
      std::map<Named, ExecutionContext>         altExecContexts = {};

      // doc/consensus/service-count.md: the names this execution has
      // called, and those called inside calls in another run mode (which
      // a node applying a block does not make as the producer did: theirs
      // is the producer's own bound and never a consensus outcome). How
      // many each may hold is set where the execution starts.
      boost::container::flat_set<Named>         calledServices;
      boost::container::flat_set<Named>         altCalledServices;
      std::uint32_t                             serviceLimit    = 0;
      std::uint32_t                             altServiceLimit = 0;
      // The limit is the chain's, on a transaction: its message names it.
      bool serviceLimitIsChains = false;

      // The count of a service's call in the run mode `verify` that is
      // open (countCall; the Rust node's VerifyCallCount).
      struct VerifyCallCount
      {
         // The codes this call has run, each by its hash
         boost::container::flat_set<Named> codes;
         // How many it may run: the limits for proofs, as read at the call
         std::uint32_t limit = 0;
         // The service that asked is in another run mode of a
         // transaction: its group is the one the codes are counted in
         bool alt = false;
      };
      std::optional<VerifyCallCount> verifyCall;
      // The instances of the service that asked, of both its groups, kept
      // aside while such a call is open (VerifyCallOpen): nothing in the
      // call reaches them or lets them go, they keep their memories, and
      // a timeout is told to them as to the call's own. Guarded by mutex
      // like the two maps above.
      std::map<Named, ExecutionContext> asideExecutionContexts = {};
      std::map<Named, ExecutionContext> asideAltExecContexts   = {};

      std::optional<Watchdog>                   watchdog;
   };

   // A SERVICE'S CALL IN THE RUN MODE `verify` THAT IS OPEN
   // (TransactionContext::execVerifyCall; the Rust node's
   // enter_verify_call and VerifyCallOpen). While this lives the context
   // is what the check of a transaction's claim has (execVerifyProof):
   // the mode of a transaction's claim, the limits for proofs, a count of
   // its own that starts at nothing, no instance, and no abort that
   // anything was told of. It holds everything that is the caller's and
   // not the callee's, and gives it back when it is destroyed: however
   // the call ends. Such a call is never open inside another: verify code
   // may not ask.
   //
   // NOT COUNTED: the Rust node gives the call a budget of claim gas
   // (doc/consensus/claims-build.md, 4.3, "A service's question") and
   // refuses a run that goes over it. This program has no claim gas yet
   // (doc/consensus/cpp-follows.md), so the code runs here as this
   // program runs the code of a transaction's claim: under the clock
   // alone. The caller's gas, where it has any, is not the call's.
   struct VerifyCallOpen
   {
      VerifyCallOpen(TransactionContext& tc, const WasmConfigRow& limits)
          : context(tc),
            dbMode(std::exchange(tc.dbMode, DbMode::verify())),
            wasmConfig(std::exchange(tc.impl->wasmConfig, limits)),
            altMode(std::exchange(tc.impl->altMode, false)),
            aborting(std::exchange(tc.aborting, false)),
            firstAbort(std::exchange(tc.firstAbort, std::nullopt)),
            fuel(std::exchange(tc.fuel, std::nullopt))
      {
         auto& impl = *tc.impl;
         assert(!impl.verifyCall);
         // The stack: what the caller has left after this call's charge,
         // and no more than the limits for proofs give a claim's code.
         // (The host function `call` gives the caller its stack back, as
         // after any call.)
         tc.remainingStack = std::min(tc.remainingStack, limits.vmOptions.max_stack_bytes);
         // What the caller exported for its next call is not for this
         // one: the callee imports no handle.
         tc.exportedHandles.clear();
         // The call's own count; what it runs is counted in the group of
         // the service that asks as well (countCall).
         impl.verifyCall.emplace();
         impl.verifyCall->limit = codeLimitOf(limits);
         impl.verifyCall->alt = altMode;
         std::lock_guard guard{impl.mutex};
         assert(impl.asideExecutionContexts.empty() && impl.asideAltExecContexts.empty());
         std::swap(impl.executionContexts, impl.asideExecutionContexts);
         std::swap(impl.altExecContexts, impl.asideAltExecContexts);
      }
      ~VerifyCallOpen()
      {
         auto& impl = *context.impl;
         {
            // New instances for each such call: these go.
            std::lock_guard guard{impl.mutex};
            impl.executionContexts.clear();
            impl.altExecContexts.clear();
            std::swap(impl.executionContexts, impl.asideExecutionContexts);
            std::swap(impl.altExecContexts, impl.asideAltExecContexts);
         }
         // The call's own count goes; what it counted in the caller's
         // group stays counted there.
         impl.verifyCall.reset();
         impl.altMode    = altMode;
         impl.wasmConfig = std::move(wasmConfig);
         context.dbMode  = dbMode;
         context.fuel    = fuel;
         // What the call was told of aborts is forgotten with it. (The
         // bytes of the abort that ended it, if one did, are in
         // abortError for the caller, which is told of it: callService.)
         context.aborting   = aborting;
         context.firstAbort = std::move(firstAbort);
         // No handle comes back from verify code.
         context.importedHandles.clear();
         context.exportedHandles.clear();
      }
      VerifyCallOpen(const VerifyCallOpen&)            = delete;
      VerifyCallOpen& operator=(const VerifyCallOpen&) = delete;

      TransactionContext&          context;
      DbMode                       dbMode;
      WasmConfigRow                wasmConfig;
      bool                         altMode;
      bool                         aborting;
      std::optional<std::string>   firstAbort;
      std::optional<std::uint64_t> fuel;
   };

   TransactionContext::TransactionContext(BlockContext&            blockContext,
                                          const SignedTransaction& signedTransaction,
                                          TransactionTrace&        transactionTrace,
                                          DbMode                   dbMode)
       : blockContext{blockContext},
         signedTransaction{signedTransaction},
         transactionTrace{transactionTrace},
         dbMode(dbMode),
         tracing(blockContext.systemContext.trace),
         impl{std::make_unique<TransactionContextImpl>(blockContext.systemContext)}
   {
      assert(blockContext.writer || dbMode.isReadOnly());
      eventStart      = blockContext.eventCount;
      streamStart     = blockContext.streamedEvents();
      sequenceStart   = blockContext.sequenceCount;
      uncaughtAtStart = std::uncaught_exceptions();
   }

   TransactionContext::~TransactionContext()
   {
      if (std::uncaught_exceptions() > uncaughtAtStart)
      {
         blockContext.rollbackEvents(eventStart, streamStart);
         blockContext.sequenceCount = sequenceStart;
         // For failTrace: the failure in flight is a service's own abort
         if (serviceAbort)
            transactionTrace.cause = 0;
      }
      if (blockContext.writer)
      {
         ownedSockets.close(*blockContext.writer, *blockContext.systemContext.sockets);
         blockContext.db.clearTemporary();
      }
   }

   void failTrace(TransactionTrace& trace, std::string_view what)
   {
      const bool service = trace.cause == std::optional<std::uint8_t>{0};
      trace.error        = std::string(what);
      if (auto cause = causeInFlight())
         trace.cause = static_cast<std::uint8_t>(*cause);
      else
         trace.cause = service ? std::uint8_t{0} : static_cast<std::uint8_t>(Cause::node);
   }

   void TransactionContext::failIfAborting() const
   {
      if (aborting)
      {
         static constexpr std::string_view cause =
             "a service went on after it was told of an abort";
         // A developer (a trace is kept) also sees where it began
         if (firstAbort && tracing)
            fail(Cause::refused, std::string(cause) + ": " + *firstAbort);
         fail(Cause::refused, cause);
      }
   }

   bool TransactionContext::timedOut() const
   {
      std::lock_guard guard{impl->mutex};
      return impl->timedOut;
   }

   static void execGenesisAction(TransactionContext& self, const Action& action);
   static void execProcessTransaction(TransactionContext& self);

   // The node's own transaction at the start of a block
   // (BlockContext::callStartBlock), known by its form, so that the node
   // that produces a block and every node that applies it know the same
   // transaction: exactly one action, from no account, to the transaction
   // service's `startBlock`. (The transaction service lets one such
   // transaction run in a block and no account send one.)
   static bool isStartOfBlock(const SignedTransaction& signedTransaction)
   {
      auto actions = (*signedTransaction.transaction).actions();
      if (actions.size() != 1)
         return false;
      auto action = actions[0];
      return action.sender() == AccountNumber{} && action.service() == transactionServiceNum &&
             action.method() == MethodNumber{"startBlock"};
   }

   void TransactionContext::execTransaction()
   try
   {
      // Propagate this request's budget/cancellation into synchronous storage-owner jobs.
      auto         storageAccounting = impl->watchdog->accountingScope();
      ScopedAtomic saved{impl->vmTimedOut};
      // Prepare for execution
      auto& db         = blockContext.db;
      config           = db.kvGetOrDefault<ConfigRow>(ConfigRow::db, ConfigRow::key());
      impl->wasmConfig = wasmConfigOf(db, transactionWasmConfigTable);
      startServiceCount(!blockContext.needGenesisAction && isStartOfBlock(signedTransaction)
                            ? ServiceCount::startOfBlock
                            : ServiceCount::transaction);
      remainingStack = impl->wasmConfig.vmOptions.max_stack_bytes;

      if (blockContext.needGenesisAction)
      {
         // TODO: full PSSZ validation, no unknown, recursive
         //       might be redundant elsewhere?
         auto trxView     = *signedTransaction.transaction;
         auto actionsView = trxView.actions();
         check(actionsView.size() == 1, "genesis transaction must have exactly 1 action");
         execGenesisAction(*this, actionsView[0].unpack());
         blockContext.needGenesisAction = false;
      }
      else
      {
         CallProfile::Scope profile{AccountNumber{"transact"}};
         execProcessTransaction(*this);
      }

      // (Nothing is done here for a transaction that changed the limits:
      // they were read when it started and it was held to those; the rows
      // it wrote were checked when it wrote them, so the next execution
      // reads values this node can honour, and the pool has room for the
      // largest of them from the start.)
   }
   catch (const accounting::Cancelled&)
   {
      throw TimeoutException{};
   }

   static void execGenesisAction(TransactionContext& self, const Action& action)
   {
      auto& atrace  = self.transactionTrace.actionTraces.emplace_back();
      if (self.tracing) atrace.action = action;
      try
      {
         auto& db   = self.blockContext.db;
         check(psio::validate_strict<GenesisActionData>(psio::pssz{}, action.rawData).ok(),
               "invalid genesis action data");
         auto data = psio::from_pssz<GenesisActionData>(psio::trusted{action.rawData});
         // The chain's debug status is the genesis record's: admission in
         // this block reads it from here, and the status row gets the
         // node's copy.
         {
            const bool debug = data.debug.value_or(false);
            auto&      first = self.blockContext.genesisDebug;
            if (first)
               check(*first == debug, "the genesis records differ in debug");
            first = debug;
            // (written by every genesis transaction, not by the first
            // alone: what one that failed wrote went with it)
            if (auto status = db.kvGet<StatusRow>(StatusRow::db, statusKey()))
            {
               status->debug = debug ? std::optional<bool>{true} : std::nullopt;
               db.kvPut(StatusRow::db, status->key(), *status);
            }
         }
         for (auto& service : data.services)
         {
            // An account whose primary is 0 is no account: the numbers 0 to 255
            // (verifyCodeRowAccount, NativeFunctions.cpp).
            check(service.service.base().value != 0,
                  "an account whose primary is 0 is no account");
            check(!db.kvGet<CodeRow>(CodeRow::db, codeKey(service.service)),
                  "account already created");
            CodeRow account{
                .codeNum = service.service,
                .flags   = service.flags,
            };
            db.kvPut(CodeRow::db, account.key(), account);
            if (service.flags & CodeRow::isVerify)
            {
               self.blockContext.modifiedAuthAccounts.insert(service.service);
            }
            // The first block's code is held to the checks of any stored
            // code: one stream, the stated size, admission.
            const auto module = storedCodeModule(
                {reinterpret_cast<const std::uint8_t*>(service.code.data()), service.code.size()},
                service.inflatedSize);
            if (service.vmType == 0)
               self.admitCode(sha256(service.code.data(), service.code.size()),
                              {reinterpret_cast<const char*>(module.data()), module.size()},
                              service.vmVersion);
            setCode(db, service.service, service.vmType, service.vmVersion, service.inflatedSize,
                    {service.code.data(), service.code.size()});
         }
      }
      catch (const std::exception& e)
      {
         atrace.error = e.what();
         throw;
      }
   }

   // Call it in the handler of the failure. `serve`: the run was a run of
   // `serve`, whose request the node answers with the refusal
   // (doc/consensus/host-api.md, section 16): who failed it is told as
   // failTrace tells it.
   static void reportError(TransactionContext& self, const ActionTrace& atrace, bool serve = false)
   {
      if (self.blockContext.writer)
      {
         std::optional<std::string> refusal;
         if (serve && atrace.error)
         {
            const auto cause = causeInFlight();
            refusal          = serveRefusal(cause               ? static_cast<std::uint32_t>(*cause)
                                            : self.serviceAbort ? 0
                                                                : static_cast<std::uint32_t>(Cause::node),
                                            *atrace.error);
         }
         self.ownedSockets.close(*self.blockContext.writer,
                                 *self.blockContext.systemContext.sockets, atrace.error,
                                 refusal ? &*refusal : nullptr);
      }
   }

   // TODO: eliminate extra copies
   static void execProcessTransaction(TransactionContext& self)
   {
      ProcessTransactionArgs args{.transaction = self.signedTransaction.transaction};

      Action action{
          .sender  = AccountNumber(),
          .service = transactionServiceNum,
          .rawData = psio::to_pssz(args),
      };
      auto& atrace  = self.transactionTrace.actionTraces.emplace_back();
      if (self.tracing) atrace.action = action;  // TODO: avoid copy and redundancy between action and atrace.action
      ActionContext ac = {self, action, self.transactionTrace.actionTraces.back()};
      try
      {
         self.countCall(transactionServiceNum);
         auto& ec = self.getExecutionContext(transactionServiceNum);
         ec.execProcessTransaction(ac);
         // The root returned although a service below it aborted
         self.failIfAborting();
      }
      catch (std::exception& e)
      {
         atrace.error = e.what();
         reportError(self, atrace);
         throw;
      }
   }

   void TransactionContext::execVerifyProof(size_t i)
   try
   {
      // Propagate this request's budget/cancellation into synchronous storage-owner jobs.
      auto storageAccounting = impl->watchdog->accountingScope();
      // TODO: PSSZ validation, allowing new fields in inner transaction. Might be redundant elsewhere?
      auto trxView    = *signedTransaction.transaction;
      auto claimsView = trxView.claims();
      check(signedTransaction.proofs.size() == claimsView.size(),
            "proofs and claims must have same size");
      auto id = sha256(signedTransaction.transaction.data(), signedTransaction.transaction.size());
      // What the keys signed is not the id but the hash over it and the
      // id of the block the transaction names (BlockContext::signedHashOf)
      execVerifyProof(blockContext.signedHashOf(signedTransaction, id), claimsView[i].unpack(),
                      signedTransaction.proofs[i]);
   }
   catch (const accounting::Cancelled&)
   {
      throw TimeoutException{};
   }

   void TransactionContext::execVerifyProof(const Checksum256& id,
                                            Claim              claim,
                                            std::vector<char>  proof)
   try
   {
      // Propagate this request's budget/cancellation into synchronous storage-owner jobs.
      auto         storageAccounting = impl->watchdog->accountingScope();
      ScopedAtomic saved{impl->vmTimedOut};
      auto&        db  = blockContext.db;
      config           = db.kvGetOrDefault<ConfigRow>(ConfigRow::db, ConfigRow::key());
      impl->wasmConfig = wasmConfigOf(db, proofWasmConfigTable);
      startServiceCount(ServiceCount::verify);
      remainingStack = impl->wasmConfig.vmOptions.max_stack_bytes;

      const Action action = makeVerify(id, claim, proof);
      execRootCalled(0, action, transactionTrace.actionTraces.emplace_back());
   }
   catch (const accounting::Cancelled&)
   {
      throw TimeoutException{};
   }

   namespace
   {
      // What an action enters in a verify run: the code its first 32 bytes
      // name, and the action that code is handed.
      //
      // WHAT CODE NAMED BY ITS HASH IS HANDED AS ITS ACTION
      // (doc/consensus/claims-build.md, H.5, "What a trace records, and
      // what the code is handed"): no sender, no name of its own, the
      // method, and as data the arguments alone, the bytes after the 32 of
      // the hash, which the library's one function gave (codeNamed,
      // verifyRunNames). The trace keeps the action as it was entered.
      struct EnteredByHash
      {
         explicit EnteredByHash(const Action& entered, const CodeNamed& code)
             : codeHash{code.codeHash}, refusal{code.refusal}
         {
            if (code)
               handed = Action{.sender  = {},
                               .service = {},
                               .method  = entered.method,
                               .rawData = {code.arguments.begin(), code.arguments.end()}};
         }
         Checksum256      codeHash;
         std::string_view refusal;
         Action           handed;
      };
   }  // namespace

   // THE ROOT OF A VERIFY RUN IS AN ACTION BY HASH, whichever door led here
   // (claims-build.md, H.5, "The root has a rule"): its `service` is 0, its
   // `sender` is 0 and its data begins with the 32 bytes of the code's
   // hash, each refused in its own words before anything is counted or
   // loaded. The rule is the library's (verifyRunNames). The trace records
   // the action as it was entered; the code is handed it without the 32
   // bytes.
   //
   // For the code of a transaction's claim V1 and V3 follow, with the
   // claim's texts, before the code is counted or loaded (H.3). For a
   // producer's claim the list is asked where the code is looked for (P1:
   // findCode).
   //
   // In both verify modes the root is the code of a claim, a transaction's
   // or a producer's, and it accepts by returning the one byte 01 (H.3,
   // V5; 5.3, P4). That is asked here and nowhere else, so that no entry
   // which leads here goes round it. The Rust node's `exec_root_called`.
   void TransactionContext::execRootCalled(uint64_t      callerFlags,
                                           const Action& action,
                                           ActionTrace&  atrace)
   {
      if (tracing) atrace.action = action;
      std::optional<EnteredByHash> byHash;
      if (dbMode.verifyOnly)
         byHash.emplace(action, verifyRunNames(action));
      ActionContext ac = {*this, byHash && byHash->refusal.empty() ? byHash->handed : action,
                          atrace};
      try
      {
         Named named = action.service;
         if (byHash)
         {
            check(byHash->refusal.empty(), Cause::argument, byHash->refusal);
            named = byHash->codeHash;
            if (dbMode.verifyByHash())
               checkClaimedCode(blockContext.db, byHash->codeHash);
         }
         CallProfile::Scope profile{action.service};
         auto               before = impl->executionContexts.size() + impl->altExecContexts.size();
         auto               t0     = profile.on ? CallProfile::now() : 0;
         countCall(named);
         auto& ec = getExecutionContext(named);
         if (profile.on)
         {
            profile.ctx = CallProfile::now() - t0;
            profile.created =
                impl->executionContexts.size() + impl->altExecContexts.size() != before;
         }
         ec.execCalled(callerFlags, ac);
         failIfAborting();
         // The code a claim names accepts by returning the one byte 01
         // and in no other way
         check(!dbMode.verifyOnly || (atrace.rawRetval.size() == 1 && atrace.rawRetval[0] == 1),
               Cause::refused, claimNotAccepted);
      }
      catch (std::exception& e)
      {
         atrace.error = e.what();
         reportError(*this, atrace);
         throw;
      }
   }

   void TransactionContext::execNonTrxAction(uint64_t      callerFlags,
                                             const Action& action,
                                             ActionTrace&  atrace)
   try
   {
      // Propagate this request's budget/cancellation into synchronous storage-owner jobs.
      auto         storageAccounting = impl->watchdog->accountingScope();
      ScopedAtomic saved{impl->vmTimedOut};
      auto&        db      = blockContext.db;
      config               = db.kvGetOrDefault<ConfigRow>(ConfigRow::db, ConfigRow::key());
      auto wasmConfigTable = dbMode.verifyOnly ? proofWasmConfigTable : transactionWasmConfigTable;
      impl->wasmConfig     = wasmConfigOf(db, wasmConfigTable);
      // A trial run of a transaction is counted as the transaction is.
      startServiceCount(dbMode.verifyOnly     ? ServiceCount::verify
                        : dbMode.isSubjective ? ServiceCount::node
                                              : ServiceCount::transaction);
      remainingStack = impl->wasmConfig.vmOptions.max_stack_bytes;

      execRootCalled(callerFlags, action, atrace);
   }
   catch (const accounting::Cancelled&)
   {
      throw TimeoutException{};
   }

   void TransactionContext::execAgain(std::uint64_t gas, const Action& action)
   {
      transactionTrace = TransactionTrace{};
      storageUsage     = {};
      callDepth        = 0;
      // (the context is the service's for the block: each action, an index
      // request or the call at the block's end, has its own share of
      // sequence numbers)
      sequenceTaken = 0;
      importedHandles.clear();
      exportedHandles.clear();
      fuel = gas;
      execNonTrxAction(0, action, transactionTrace.actionTraces.emplace_back());
   }

   void failClaimRunOver()
   {
      fail(Cause::gas, claim_gas::to_string(claim_gas::Refusal::runOver));
   }

   void TransactionContext::countClaim(std::uint64_t gas, ClaimDraws draws)
   {
      fuel        = gas;
      claimDraws  = draws;
      claimGiven  = gas;
      claimCalled = 0;
      claimPages  = 0;
      claimCalledCodes.clear();
   }

   std::optional<claim_gas::Run> TransactionContext::claimRun() const
   {
      if (!claimDraws || !fuel || *fuel == 0)
         return std::nullopt;
      // (what the node drew for the codes and the pages is in what the run
      // used: it is kept apart, by their numbers)
      return claim_gas::Run{.counted = (claimGiven - *fuel) - claimCalled * claimDraws->setup -
                                       claimPages * claimDraws->page,
                            .called  = claimCalled,
                            .pages   = claimPages};
   }

   bool TransactionContext::pays(unsigned __int128 amount)
   {
      if (!fuel)
         return true;
      if (*fuel < amount)
      {
         fuel         = 0;
         serviceAbort = false;
         return false;
      }
      fuel = *fuel - static_cast<std::uint64_t>(amount);
      return true;
   }

   void TransactionContext::draw(unsigned __int128 amount)
   {
      if (!pays(amount))
         failClaimRunOver();
   }

   WasmCache TransactionContext::codeCache() const
   {
      auto& own = blockContext.systemContext.wasmCache;
      if (dbMode.verifyByHash() && claimDraws)
         return own.claims();
      return own;
   }

   void TransactionContext::execCalledAction(uint64_t      callerFlags,
                                             const Action& action,
                                             ActionTrace&  atrace)
   try
   {
      // Propagate this request's budget/cancellation into synchronous storage-owner jobs.
      auto storageAccounting = impl->watchdog->accountingScope();
      if (tracing) atrace.action = action;
      // A CALL BY VERIFY CODE NAMES ITS CALLEE BY HASH (claims-build.md,
      // H.5, place 2): `service` 0 and the 32 bytes before the arguments,
      // each refused in its own words, by the library's one function. The
      // trace has the action as the caller wrote it; the callee is handed
      // it without the 32 bytes, and told nothing of its caller (whose own
      // number is 0: the rule of every call held the sender to it).
      std::optional<EnteredByHash> byHash;
      if (dbMode.verifyOnly)
         byHash.emplace(action, codeNamed(action));
      ActionContext ac = {*this, byHash && byHash->refusal.empty() ? byHash->handed : action,
                          atrace};
      try
      {
         Named named = action.service;
         if (byHash)
         {
            check(byHash->refusal.empty(), Cause::argument, byHash->refusal);
            named = byHash->codeHash;
         }
         CallProfile::Scope profile{action.service};
         auto               before = impl->executionContexts.size() + impl->altExecContexts.size();
         auto               t0     = profile.on ? CallProfile::now() : 0;
         countCall(named);
         auto& ec = getExecutionContext(named);
         if (profile.on)
         {
            profile.ctx     = CallProfile::now() - t0;
            profile.created = impl->executionContexts.size() + impl->altExecContexts.size() != before;
         }
         ec.execCalled(callerFlags, ac);
      }
      catch (std::exception& e)
      {
         atrace.error = e.what();
         throw;
      }
   }
   catch (const accounting::Cancelled&)
   {
      throw TimeoutException{};
   }

   void TransactionContext::execCalledAction(uint64_t      callerFlags,
                                             const Action& action,
                                             ActionTrace&  atrace,
                                             CallFlags     flags)
   try
   {
      // Propagate this request's budget/cancellation into synchronous storage-owner jobs.
      auto storageAccounting = impl->watchdog->accountingScope();
      if (flags == CallFlags::none)
      {
         execCalledAction(callerFlags, action, atrace);
      }
      else if (flags == CallFlags::runModeVerify)
      {
         // (the caller's flags do not reach the callee: no account calls
         // it)
         execVerifyCall(action, atrace);
      }
      else
      {
         // Only a service whose code row allows the mode is called in it,
         // whoever the caller is (gofractally/psibase#2416). This call, which
         // changes the run mode, is the only one checked: a plain call made
         // from inside it reaches a service in this mode whatever its flags.
         // The chain's
         // row decides, not the code that will run (a node may run its own
         // in place of it), and it is asked before anything else so that a
         // node that makes the call and one that only reads its recorded
         // result refuse the same transactions.
         {
            auto callee = blockContext.db.kvGet<CodeRow>(DbId::native, codeKey(action.service));
            if (flags == CallFlags::runModeCallback)
               check(callee && (callee->flags & CodeRow::allowCallbackMode), Cause::refused,
                     "service may not be called in callback mode");
            else
               check(callee && (callee->flags & CodeRow::allowSubjectiveMode), Cause::refused,
                     "service may not be called in subjective mode");
         }
         callerFlags |= ExecutionContext::callerSudo;
         auto scopedChangeMode = [&]()
         {
            assert(!impl->altMode);
            assert(dbMode.isSync);
            assert(!dbMode.isSubjective);
            impl->altMode       = true;
            dbMode.isSync       = flags == CallFlags::runModeCallback;
            dbMode.isSubjective = true;
            return psibase::finally{[this]
                                 {
                                    impl->altMode       = false;
                                    dbMode.isSync       = true;
                                    dbMode.isSubjective = false;
                                 }};
         };

         exportedHandles.clear();
         if (blockContext.isProducing)
         {
            auto mode = scopedChangeMode();
            execCalledAction(callerFlags, action, atrace);
            subjectiveData.push_back(atrace.rawRetval);
         }
         else
         {
            if (flags == CallFlags::runModeCallback)
            {
               // What this node's run of the call does is the node's own
               // business: it may run code of its own in place of the
               // chain's, and the transaction is answered what the block
               // recorded. So the run leaves no mark of an abort on the
               // transaction (gofractally/psibase#3326): what the context
               // knows of aborts is set aside for the run and put back
               // when the run has ended, however it ended. Left in place,
               // a dropped abort of which a callee had been told kept the
               // transaction aborting (the caller's `call` then failed it,
               // NativeFunctions.cpp, callService, and the node refused a
               // block its producer had made); and any dropped abort made
               // the node's next failure pass for a service's own, so that
               // its caller was told of an abort, with the dropped one's
               // bytes, and a later abort was named by the dropped one.
               //
               // Declared before the `try`, so that it outlives the handler
               // below: the handler throws (the timeout, out of
               // clearAltExecutionContexts), and the marks are put back on
               // that way out as on the others.
               AbortMarksAside marks{*this};
               try
               {
                  auto mode = scopedChangeMode();
                  execCalledAction(callerFlags, action, atrace);
                  // A service that was told of an abort inside the run and
                  // returned went on: the run's failure, dropped like the
                  // others, and what this node's trace has at the call.
                  // (Seen here, while the run's marks are still in place:
                  // the caller's `call` looks only after this.)
                  try
                  {
                     failIfAborting();
                  }
                  catch (std::exception& e)
                  {
                     atrace.error = e.what();
                     throw;
                  }
               }
               catch (...)
               {
                  // These can be cleared safely, because none of them
                  // are currently running.
                  impl->clearAltExecutionContexts();
               }
            }
            auto& subjective = signedTransaction.subjectiveData;
            check(subjective && nextSubjectiveRead < subjective->size(), "missing subjective data");
            atrace.rawRetval = (*subjective)[nextSubjectiveRead++];
         }
         importedHandles.clear();
      }
   }
   catch (const accounting::Cancelled&)
   {
      throw TimeoutException{};
   }

   // A SERVICE HAS A CLAIM CHECKED (doc/consensus/claims-build.md, 3.5):
   // `call` with the flag value 3. The action is an action by hash (H.5,
   // place 3): `service` 0 and the 32 bytes of the code's hash before the
   // arguments, each refused in its own words. The node runs that code as
   // it runs the code a transaction's claim names (3.2): found by V1 and
   // V3 on the state as it is at the call, loaded under the limits for
   // proofs as that state has them (V4), entered with no sender and no
   // name, in the mode of a transaction's claim, with instances of its
   // own that are let go when the call ends. The asker wrote its own
   // account as the sender, as the rule of every call asks; the node
   // hands on none of it and records none of it.
   //
   // What the code returned is the caller's to read: the node decides
   // nothing (there is no V5 here) and records nothing, so a node that
   // applies a block makes the call as the producer did.
   //
   // An abort made by the code is an answer too (callService tells the
   // caller and does not end its run). Whatever else ends the call is the
   // node's and ends the run of the service that asked.
   //
   // The Rust node's exec_verify_call, WITHOUT ITS BUDGET (VerifyCallOpen).
   void TransactionContext::execVerifyCall(const Action& asked, ActionTrace& atrace)
   {
      auto& db = blockContext.db;
      // Entered as a claim's code is: by nobody
      Action action = asked;
      action.sender = {};
      if (tracing)
         atrace.action = action;
      const EnteredByHash byHash{action, codeNamed(action)};
      ActionContext       ac = {*this, byHash.refusal.empty() ? byHash.handed : action, atrace};
      try
      {
         check(byHash.refusal.empty(), Cause::argument, byHash.refusal);
         // V1 and V3, with the claim's texts; then the limits for proofs,
         // read from the state at this call (a chain that wrote none has
         // the default of their table, as for a claim: wasmConfigOf)
         checkClaimedCode(db, byHash.codeHash);
         const auto limits = wasmConfigOf(db, proofWasmConfigTable);
         // (the caller's context comes back when this is destroyed,
         // however the call ends)
         VerifyCallOpen open{*this, limits};
         // The count, then V4 (the code is admitted and compiled under
         // the limits for proofs where it is first loaded)
         const Named named = byHash.codeHash;
         countCall(named);
         auto& ec = getExecutionContext(named);
         ec.execCalled(0, ac);
         // The code returned although code it called had aborted: the
         // node's refusal, as for any service that goes on. It is asked
         // here because what the call was told of aborts is forgotten
         // with it.
         failIfAborting();
      }
      catch (std::exception& e)
      {
         atrace.error = e.what();
         throw;
      }
   }

   // TODO: different wasmConfig, controlled by config file
   void TransactionContext::execServe(const Action& action, ActionTrace& atrace)
   try
   {
      // Propagate this request's budget/cancellation into synchronous storage-owner jobs.
      auto         storageAccounting = impl->watchdog->accountingScope();
      ScopedAtomic saved{impl->vmTimedOut};
      auto&        db  = blockContext.db;
      config           = db.kvGetOrDefault<ConfigRow>(ConfigRow::db, ConfigRow::key());
      impl->wasmConfig = wasmConfigOf(db, transactionWasmConfigTable);
      startServiceCount(ServiceCount::node);
      remainingStack = impl->wasmConfig.vmOptions.max_stack_bytes;

      if (tracing) atrace.action = action;
      ActionContext ac = {*this, action, atrace};
      try
      {
         countCall(action.service);
         auto& ec = getExecutionContext(action.service);
         ec.execServe(ac);
         failIfAborting();
      }
      catch (std::exception& e)
      {
         atrace.error = e.what();
         reportError(*this, atrace, true);
         throw;
      }
   }
   catch (const accounting::Cancelled&)
   {
      throw TimeoutException{};
   }

   void TransactionContext::execExport(std::string_view fn,
                                       const Action&    action,
                                       ActionTrace&     atrace)
   try
   {
      // Propagate this request's budget/cancellation into synchronous storage-owner jobs.
      auto         storageAccounting = impl->watchdog->accountingScope();
      ScopedAtomic saved{impl->vmTimedOut};
      auto&        db  = blockContext.db;
      config           = db.kvGetOrDefault<ConfigRow>(ConfigRow::db, ConfigRow::key());
      impl->wasmConfig = wasmConfigOf(db, transactionWasmConfigTable);
      startServiceCount(ServiceCount::node);
      remainingStack = impl->wasmConfig.vmOptions.max_stack_bytes;

      if (tracing) atrace.action = action;
      ActionContext ac = {*this, action, atrace};
      try
      {
         countCall(action.service);
         auto& ec = getExecutionContext(action.service);
         ec.exec(ac, fn);
         failIfAborting();
      }
      catch (std::exception& e)
      {
         atrace.error = e.what();
         reportError(*this, atrace);
         throw;
      }
   }
   catch (const accounting::Cancelled&)
   {
      throw TimeoutException{};
   }

   void TransactionContext::startServiceCount(ServiceCount kind)
   {
      impl->calledServices.clear();
      impl->altCalledServices.clear();
      impl->serviceLimitIsChains = false;
      // Calls in another run mode inside a transaction, and executions
      // that are the node's own (queries, callbacks to node-local
      // services, its run queue): the node's bound.
      //
      // No limit is above what the row checks accept
      // (verifyConfigRow, verifyWasmConfigRow): the pool has
      // WasmConfigRow::executionMemorySlots slots, which is room for the
      // execution's own services and those of the other run modes
      // whatever the rows say.
      auto nodeBound        = codeLimitOf(impl->wasmConfig);
      impl->altServiceLimit = nodeBound;
      switch (kind)
      {
         case ServiceCount::transaction:
            impl->serviceLimit =
                std::min(config.servicesLimit(), ConfigRow::servicesPerTransactionCeiling);
            impl->serviceLimitIsChains = true;
            break;
         case ServiceCount::startOfBlock:
            // The node's own transaction at the start of a block is not
            // held to a number the producers set: no setting may stop it.
            impl->serviceLimit = ConfigRow::servicesPerTransactionCeiling;
            break;
         case ServiceCount::verify:
            // The chain's limit for proofs (the proof wasm configuration)
            impl->serviceLimit = nodeBound;
            break;
         case ServiceCount::node:
            impl->serviceLimit = nodeBound;
            break;
      }
   }

   void TransactionContext::countCall(const Named& service)
   {
      // While a service's call in the run mode `verify` is open the group
      // is that of the service that asked.
      const bool alt    = impl->verifyCall ? impl->verifyCall->alt : impl->altMode;
      auto&      called = alt ? impl->altCalledServices : impl->calledServices;
      auto       limit  = alt ? impl->altServiceLimit : impl->serviceLimit;
      // The group has no room: its words, whichever kind is refused.
      // (Accounts and the codes a service asked by their hashes are in
      // the one set, so they have the one limit together.)
      auto countInGroup = [&]
      {
         if (called.contains(service))
            return;
         if (!hasRoom(called.size(), limit))
         {
            if (!alt && impl->serviceLimitIsChains)
               fail(Cause::limit, "service limit exceeded: at most " + std::to_string(limit) +
                                      " services in one transaction");
            fail(Cause::node, noRoomForCode);
         }
         called.insert(service);
      };
      if (!impl->verifyCall)
         return countInGroup();
      auto& call = *impl->verifyCall;
      if (call.codes.contains(service))
         return;
      // The call's own count is asked first, with 3.2's words
      check(hasRoom(call.codes.size(), call.limit), Cause::node, noRoomForCode);
      countInGroup();
      call.codes.insert(service);
   }

   std::vector<char> TransactionContext::calledServices() const
   {
      // (the set is ordered: the accounts first, by their numbers, then
      // the hashes; Named)
      std::vector<char> names;
      names.reserve(impl->calledServices.size() * 8);
      for (const auto& named : impl->calledServices)
      {
         if (const auto* account = std::get_if<AccountNumber>(&named))
         {
            auto number = account->value;
            for (int i = 0; i < 8; ++i)
            {
               names.push_back(static_cast<char>(number & 0xff));
               number >>= 8;
            }
         }
      }
      return names;
   }

   void TransactionContext::callDepthExceeded() const
   {
      fail(Cause::stack, "call depth exceeded: at most " +
                             std::to_string(config.callDepthLimit()) + " nested calls");
   }

   ExecutionContext& TransactionContext::getExecutionContext(const Named& service)
   {
      auto& executionContexts = impl->altMode ? impl->altExecContexts : impl->executionContexts;
      {
         std::lock_guard guard{impl->mutex};
         if (impl->timedOut)
            throw TimeoutException{};
         auto it = executionContexts.find(service);
         if (it != executionContexts.end())
            return it->second;
      }
      // Creating a context is billed like any other work, except for
      // compiling the service: the context pauses the budget around that
      // itself (BillingPause). Pausing here was paid for every service a
      // transaction calls, compiled or not.
      //
      // How many services an execution calls is counted at the call
      // (countCall), not here. The pool has room for the largest limits
      // a chain can have (WasmConfigRow::executionMemorySlots), so
      // neither check below is one an execution can fail. They stay
      // because the count starts again with each execution and a context
      // is not forbidden to run more than one (the tests of the storage
      // timeouts do): instances would then outnumber the names counted.
      //
      // While a service's call in the run mode `verify` is open the two
      // maps are the call's, and the caller's instances are kept aside:
      // they are counted here all the same, so that the number is of
      // every instance the context has, and they keep their memories.
      const auto asideOwn = impl->asideExecutionContexts.size();
      const auto aside    = asideOwn + impl->asideAltExecContexts.size();
      check(impl->executionContexts.size() < blockContext.systemContext.executionMemories.size(),
            Cause::node, "exceeded maximum number of running services");
      if (impl->executionContexts.size() + impl->altExecContexts.size() + aside >=
          blockContext.systemContext.executionMemories.size())
      {
         if (  // It's only on replay that we need to suppress subjective errors.
             // Don't bother in speculative or block producing mode.
             !blockContext.isProducing &&
             // If we are running in altMode, it isn't safe to clear them,
             // because some alt contexts might be running. We also don't need
             // to handle it here, because the exception will be caught when
             // exiting altMode, if it's needed.
             !impl->altMode &&
             // If there are no alt contexts, clearing them won't help.
             !impl->altExecContexts.empty())
         {
            impl->clearAltExecutionContexts();
         }
         else
         {
            fail(Cause::node, "exceeded maximum number of running services");
         }
      }
      // alt modules take memories from the back, to avoid
      // interleaving with the regular modules, so they can
      // be cleared safely.
      // (The instances of an open verify call are not alt: they take the
      // memories after those of the caller's own that are kept aside.)
      auto  memidx = impl->altMode ? blockContext.systemContext.executionMemories.size() -
                                        impl->altExecContexts.size() - 1
                                   : asideOwn + impl->executionContexts.size();
      auto& memory = blockContext.systemContext.executionMemories[memidx];
      // In a verify run the first code a check enters is the one that was
      // named; every other is code it called (for a producer's claim it is
      // asked of the list in other words: findCode).
      const bool       called = dbMode.verifyOnly && !executionContexts.empty();
      ExecutionContext execContext{*this, impl->wasmConfig.vmOptions, memory, service, called};
      std::unique_lock<std::mutex> guard{impl->mutex};
      if (impl->timedOut)
         throw TimeoutException{};
      auto& result = executionContexts.insert({service, std::move(execContext)}).first->second;
      guard.unlock();
      return result;
   }

   void TransactionContextImpl::asyncTimeout()
   {
      std::lock_guard<std::mutex> guard{mutex};
      timedOut   = true;
      vmTimedOut = true;
      // Each context is told once. On wasmtime that is enough even though
      // telling one context makes the stores of the others look (they share
      // an engine): the engine does not let a store miss a tick that arrives
      // while it is answering another (gofractally/wasmtime e1d9508,
      // gofractally/psibase#2263).
      for (auto& [_, ec] : executionContexts)
         ec.asyncTimeout();
      for (auto& [_, ec] : altExecContexts)
         ec.asyncTimeout();
      for (auto& [_, ec] : asideExecutionContexts)
         ec.asyncTimeout();
      for (auto& [_, ec] : asideAltExecContexts)
         ec.asyncTimeout();
   }

   TransactionContext::BillingPause::BillingPause(TransactionContext& context) : context(context)
   {
      context.impl->watchdog->pause();
   }
   TransactionContext::BillingPause::~BillingPause()
   {
      context.impl->watchdog->resume();
   }

   bool TransactionContext::chainDebug()
   {
      if (blockContext.isGenesisBlock)
         return blockContext.genesisDebug.value_or(false);
      auto status = blockContext.db.kvGet<StatusRow>(StatusRow::db, statusKey());
      return status && status->isDebug();
   }

   void TransactionContext::admitCode(const Checksum256&    hash,
                                      std::span<const char> code,
                                      std::uint8_t          vmVersion,
                                      bool                  local)
   {
      const auto scope = local          ? AdmissionScope::local
                         : chainDebug() ? AdmissionScope::debugChain
                                        : AdmissionScope::chain;
      refusalIsCode(
          [&]
          {
             admitNativeWasm({reinterpret_cast<const std::uint8_t*>(code.data()), code.size()},
                             impl->wasmConfig.vmOptions, vmVersion, scope);
          });
      BillingPause unbilled{*this};
      prepareCode(hash, vmVersion, [&] { return code; }, true);
   }

   void TransactionContext::codeNotCompiled(const Checksum256&                            hash,
                                            std::uint8_t                                  vmVersion,
                                            const std::function<std::span<const char>()>& code)
   {
      prepareCode(hash, vmVersion, code, false);
   }

   // Called with billing paused. `written`: the code row is being written;
   // otherwise the code is about to be executed and the engine has no module.
   void TransactionContext::prepareCode(const Checksum256&                            hash,
                                        std::uint8_t                                  vmVersion,
                                        const std::function<std::span<const char>()>& code,
                                        bool                                          written)
   {
      // (the cache the code is to run on: for a counted run of verify
      // code the one of the claim engines, where the module is another)
      auto        cache   = codeCache();
      const auto& options = impl->wasmConfig.vmOptions;
      // A transaction of a block, as opposed to a callback, a query or a
      // signature check.
      const bool inBlock = !dbMode.isSubjective && dbMode.isSync && dbMode.sockets;
      const bool speculative =
          speculativeRun ||
          (!dbMode.isSubjective && dbMode.isSync && !dbMode.sockets && !dbMode.verifyOnly);
      if (speculative)
      {
         // The run waits for the compile, but not on its own thread: the
         // compile has a bound of its own, after which it is abandoned
         // (WasmCache). A run that finds the module being compiled waits
         // like the one that started the compile, but only that one caused
         // it.
         const auto begin   = RunClock::now();
         const auto compile = cache.compileForSpeculativeRun(hash, code(), options, vmVersion);
         if (compile.start == WasmCache::CompileStart::ready)
            return;
         if (compile.start == WasmCache::CompileStart::full)
            throw std::runtime_error(
                "this node is compiling as many services as it does at once; try again "
                "shortly");
         if (compile.start == WasmCache::CompileStart::notRetried)
         {
            // Nothing was compiled for this run, and nothing is charged.
            auto utc = [](std::chrono::system_clock::time_point time)
            {
               const std::time_t seconds = std::chrono::system_clock::to_time_t(time);
               std::tm           parts{};
               gmtime_r(&seconds, &parts);
               char text[32];
               std::strftime(text, sizeof(text), "%Y-%m-%dT%H:%M:%SZ", &parts);
               return std::string(text);
            };
            const auto& given = *compile.notRetried;
            throw std::runtime_error(
                "service code did not compile within " +
                std::to_string(
                    std::chrono::duration_cast<std::chrono::milliseconds>(given.bound).count()) +
                " ms on this node at " + utc(given.at) + " and is not being retried until " +
                utc(given.until));
         }
         if (compile.start == WasmCache::CompileStart::started)
            startedCompileTime += RunClock::now() - begin;
         if (compile.wait == WasmCache::CompileWait::inFlight)
            throw std::runtime_error(
                "service code is still being compiled on this node; try again shortly");
         // The same outcome for the run. The compile is not going on: a
         // retry starts it again, under the same bound.
         if (compile.wait == WasmCache::CompileWait::abandoned)
            throw std::runtime_error(
                "service code took too long to compile on this node and the compile was "
                "stopped");
      }
      else if (inBlock && blockContext.deferUncompiledCode)
      {
         if (cache.mustDefer(hash, code, options, vmVersion))
         {
            blockContext.deferral = "service code " + loggers::to_string(hash) +
                                    " is not compiled on this node yet";
            // Code that is only being stored does not stop the run: the
            // transaction goes on, so that every module it stores is
            // being compiled by the time it is offered again, and
            // BlockContext::exec discards it at the end. Code that has to
            // be executed stops it here.
            if (!written)
               throw TransactionDeferred{*blockContext.deferral};
         }
      }
      else if (inBlock && !blockContext.isProducing)
      {
         // Applying a block: nothing here waits for a compile except the
         // first execution of the code.
         if (written)
            cache.compileInBackground(hash, code(), options, vmVersion);
         else
            cache.awaitCompile(hash, options, vmVersion);
      }
      else if (written)
         cache.compileAhead(hash, code(), options, vmVersion);
      else
         cache.awaitCompile(hash, options, vmVersion);
   }

   std::chrono::nanoseconds TransactionContext::getBillableTime()
   {
      return impl->watchdog->elapsed();
   }

   const VMOptions& TransactionContext::vmOptions() const
   {
      return impl->wasmConfig.vmOptions;
   }

   void TransactionContext::setWatchdog(RunClock::duration watchdogLimit)
   {
      impl->watchdog->setLimit(watchdogLimit);
   }  // TransactionContext::setWatchdog

   const WasmConfigRow& TransactionContext::getWasmConfig() const
   {
      return impl->wasmConfig;
   }

   psizam::detail::stack_manager& TransactionContext::getAltStack()
   {
      return impl->altStack;
   }
}  // namespace psibase
