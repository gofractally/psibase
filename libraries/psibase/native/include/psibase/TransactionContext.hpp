#pragma once

#include <boost/container/flat_map.hpp>
#include <chrono>
#include <functional>
#include <psibase/BlockContext.hpp>
#include <psibase/BucketSet.hpp>
#include <psibase/Failure.hpp>
#include <psibase/Socket.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/claims.hpp>
#include <psibase/finally.hpp>

namespace psizam::detail
{
   struct stack_manager;
}

namespace psibase
{

   struct TransactionContextImpl;
   struct VerifyCallOpen;

   // WHAT THE NODE DRAWS FROM A COUNTED RUN OF VERIFY CODE besides what its
   // calls to the node cost (doc/consensus/claims-build.md, 4.1): the
   // chain's `setup` for each code the run calls, the first time the check
   // enters it, and for each 64 KiB page of memory an instance of the
   // check holds, the chain's page (a quarter of the `setup`, rounded
   // down). The Rust node's `ClaimDraws`.
   struct ClaimDraws
   {
      std::uint64_t setup = 0;
      std::uint64_t page  = 0;

      // The draws under a chain's pair
      static constexpr ClaimDraws of(const claim_gas::Pair& pair)
      {
         return {.setup = pair.setup, .page = claim_gas::page(pair.setup)};
      }
      // Nothing for a code or a page: a run that has no transaction and so
      // no pair. What it called and how many pages it held are counted all
      // the same.
      static constexpr ClaimDraws nothing() { return {}; }
      friend bool                 operator==(const ClaimDraws&, const ClaimDraws&) = default;
   };

   // WHAT THE CHECK OF A TRANSACTION'S PROOFS LEFT FOR ITS RUN
   // (doc/consensus/claims-build.md, 4.2, G6: a put that changes the
   // claim gas pair is held to the proofs of the transaction that makes
   // it). The Rust node's `ProofsOf`.
   struct ProofsOf
   {
      enum Kind
      {
         // No transaction whose proofs this node checked is being run:
         // the block's start, a callback, a query, anything a node runs
         // for itself. Such a run changes no pair.
         unchecked,
         // The transaction being run, accepted by the check of its
         // proofs: its budget and what each claim's run left.
         checked,
         // A transaction of a block that a node executes without running
         // the code of its claims: a node that takes the producers' word
         // for proofs. What it knows of the transaction with no run, the
         // budget it states and how many claims it has, is held to the
         // two parts of the rule that need no more; the two that need
         // what the runs left are the producers' word. (No node of this
         // program is such a node: nothing says this kind but a test.)
         notRun,
         // The rule is not this run's to ask: a node's trial run of a
         // transaction decides no block, and has no check of its proofs
         // in hand.
         notJudged,
      };
      Kind kind = unchecked;
      // The transaction's claimBudget (checked, notRun)
      std::uint16_t budget = 0;
      // What each claim's run left, in the order of the claims (checked)
      std::vector<claim_gas::Run> runs;
      // How many claims the transaction has (notRun)
      std::size_t claims = 0;
   };

   // TODO: handle unpacking within TransactionContext?
   //       * Verify unpack of signed, no extra fields
   //       * Allow inner Transaction to have extra fields; transact should verify instead
   //       Might be redundant elsewhere?
   struct TransactionContext
   {
      BlockContext&                       blockContext;
      const SignedTransaction&            signedTransaction;
      TransactionTrace&                   transactionTrace;
      ConfigRow                           config;
      // Counted by kvPut and kvRemove; read by kvGetStorageUsage
      StorageUsage                        storageUsage;
      // What the check of this transaction's proofs left (ProofsOf). The
      // block context that runs a transaction says it, of one a door
      // told it of (BlockContext::proofsOf, in exec); a trial run has
      // notJudged (BlockContext::callRun). Every other context has
      // `unchecked`, and its puts change no claim gas pair.
      ProofsOf                            proofs;
      std::uint32_t                       remainingStack = 0;
      // Gas: what the service the node enters next may use, counted by the
      // engine (WasmCache::metered). Set by what runs a service under a gas
      // limit; the service's instance is given it where the node enters the
      // service (if the instance is made there: before its start function
      // and its `start` export, which run under it too), and what is left
      // is put back here when that call ends, however it ends. Only an
      // engine that counts gas has anything to put back: after a call
      // through any other cache this has no value. Without a value nothing
      // is given and nothing is read. An index service, which runs under
      // a gas limit, calls no other service; in a counted run of verify
      // code the gas goes with a call between codes and comes back with
      // what the called code left (NativeFunctions' callService).
      std::optional<std::uint64_t> fuel;
      // THE COUNT OF A CLAIM'S RUN (countClaim; doc/consensus/claims-build.md,
      // 4.1 and 4.4). The draws the node makes from the run's gas; what
      // the run was given; how many codes it called (each drew a `setup`),
      // which, by their hashes in the order they were first entered; and
      // how many pages of memory its instances held, those they were made
      // with and those the node found them grown by (each drew a page).
      // Without draws no run of this context is a counted claim's.
      std::optional<ClaimDraws> claimDraws;
      std::uint64_t             claimGiven  = 0;
      std::uint64_t             claimCalled = 0;
      std::uint64_t             claimPages  = 0;
      std::vector<Checksum256>  claimCalledCodes;
      // For a test: the engine fails under the next call into a service,
      // once (the engine's own error, where the node would meet one).
      bool engineFailsNext = false;
      // How many calls are open below the action the node started
      // (ConfigRow::maxCallDepth, gofractally/psibase#2409)
      std::uint32_t                       callDepth = 0;
      std::chrono::steady_clock::duration databaseTime;
      DbMode                              dbMode;
      std::vector<std::vector<char>>      subjectiveData;
      size_t                              nextSubjectiveRead = 0;

      std::vector<Bucket> importedHandles;
      std::vector<Bucket> exportedHandles;

      // sockets that will be closed when the transaction context finishes
      SocketAutoCloseSet ownedSockets;

      // UI events (gofractally/psibase#2311): what the block had emitted
      // when this context began. If the context ends by an exception, what
      // it emitted is forgotten, like its writes.
      BlockContext::EventMark eventStart      = {};
      UiEventBlock::Mark      streamStart     = {};
      // The block's count of sequence numbers when this context began
      // (getSequence): put back with the events if it ends by an exception.
      std::uint32_t sequenceStart = 0;
      // How many numbers this execution was given by getSequence
      // (sequenceShare, gofractally/psibase#2655). A context is one
      // execution: a transaction, or a trial run of one. A context that is
      // kept for more (execAgain) begins each of them at 0.
      std::uint32_t             sequenceTaken   = 0;
      int                       uncaughtAtStart = 0;

      // Whether this context keeps a trace (SystemContext::trace)
      const bool tracing;

      // A service's abort (doc/consensus/host-api.md, "Aborts") stops at
      // the call that reached the aborting service, and that call returns
      // -size(error) - 1.
      //
      // Set by abortMessage as it throws: the exception in flight is a
      // service's abort and not a failure of the node (a limit, a timeout,
      // a trap), which is never given to a caller.
      bool serviceAbort = false;
      // What the service that aborted last passed to abortMessage
      std::vector<char> abortError;
      // A service has aborted and a caller was told. The transaction is
      // failed whatever happens next.
      bool aborting = false;
      // THE RUN OF A CLAIM'S CODE MADE A CALL (the host function `call`,
      // which says so before it looks at the call). The outcome of such a
      // run hangs on more of the state than the claim's own code and the
      // limits for proofs: on each code it called, as the state holds it,
      // and on the limit of calls open one inside another. A token is
      // made over none of that here, so the token of such a run is one no
      // check takes (BlockContext::claimRunContext).
      bool verifyMadeCall = false;
      // The first abort, as the transaction's error reads today. A trace
      // is a developer's view, so with one the transaction's error stays
      // this whatever the callers above replaced it with.
      std::optional<std::string> firstAbort;
      // The node's own failure for a service that goes on after `call`
      // told it of an abort: it made a host call other than abortMessage or
      // a user interface event, or it returned. No caller runs after this.
      void failIfAborting() const;
      // Whether this run is out of time: asked by the node's own loops
      // (a range of rows), which end then as wasm would.
      bool timedOut() const;

      // One more call is open until what this returns is destroyed. Fails,
      // in the caller, if that is deeper than the chain allows: before the
      // call has a trace, so that no trace is deeper than the limit.
      [[nodiscard]] auto enterCall()
      {
         if (callDepth >= config.callDepthLimit())
            callDepthExceeded();
         ++callDepth;
         return psibase::finally{[this] { --callDepth; }};
      }
      [[noreturn]] void callDepthExceeded() const;

      // The code an execution calls, counted as
      // doc/consensus/service-count.md defines: the code `service` names
      // receives a call. Fails, before anything is looked up or
      // instantiated, if it is code this execution has not called and the
      // execution may call no more. It is counted by what names it
      // (Named): an account, or the hash of code named by its hash.
      void countCall(const Named& service);
      // The accounts of this execution's own count, as a privileged
      // service is told them (getCalledServices): 8 bytes each, the low
      // byte first, the lowest number first. Made when a service asks:
      // nothing is kept for it. Not the names of calls in another run
      // mode (theirs is the producer's own count, which a node that
      // applies the block does not make), and not code named by its
      // hash, which is counted beside the accounts and has no number.
      // The twin of the Rust node's called_services.
      std::vector<char> calledServices() const;
      // Which limit an execution's count is held to
      enum class ServiceCount
      {
         transaction,  // ConfigRow::maxServicesPerTransaction
         startOfBlock, // the node's own transaction: the constant
         verify,       // the proof wasm configuration's numExecutionMemories
         node,         // not consensus: the node's bound
      };
      void startServiceCount(ServiceCount kind);

      TransactionContext(BlockContext&            blockContext,
                         const SignedTransaction& signedTransaction,
                         TransactionTrace&        transactionTrace,
                         DbMode                   dbMode);
      ~TransactionContext();

      // Caution: each call to exec*(), except execCalledAction(),
      //          must be in a fresh TransactionContext instance.
      // Claim `i` of the transaction: its verify code is handed the hash
      // the transaction's keys signed (BlockContext::signedHashOf)
      void execVerifyProof(size_t i);

      // A claim that is not a transaction's (a block's signature, a signed
      // message): its verify code is handed `id` as it is. The check of
      // one claim, entered as every door enters a claim's code: by the
      // action the library's one place forms (makeVerify: claims-build.md,
      // H.5).
      void execVerifyProof(const Checksum256& id, Claim claim, std::vector<char> proof);
      void execTransaction();

      void execNonTrxAction(uint64_t callerFlags, const Action& act, ActionTrace& atrace);
      // One more action of the node's own in a context that is kept, with
      // the instance its service has from the actions before: the events
      // of one block for an index service (IndexThreads.hpp). `gas`: what
      // the action may use (`fuel`). The trace is this context's and holds
      // this action only. If it throws, the caller drops the context: what
      // the service did to its memory cannot be undone.
      void execAgain(std::uint64_t gas, const Action& act);

      // THE NEXT RUN OF VERIFY CODE THIS CONTEXT MAKES IS COUNTED: it has
      // `gas` and no more, across every code it enters, and the node draws
      // from the same gas by `draws` (doc/consensus/claims-build.md, 4.1,
      // 4.4). It runs on the engines that count a claim's gas
      // (WasmCache::claims). What is left afterwards is in `fuel`: nothing
      // left is a run over what it was given. The Rust node's
      // `count_claim`.
      //
      // THE CHECK OF A TRANSACTION'S PROOFS ASKS IT, at the door of a
      // block and in a node's own pre-check of a pushed transaction
      // (BlockContext::runClaim). A service's question and a check run by
      // itself do not yet: they run as they did, on the engines that
      // count nothing (doc/consensus/cpp-follows.md).
      void countClaim(std::uint64_t gas, ClaimDraws draws);
      // What a counted run that has ended left, apart from the pair it was
      // made under. None: the run is not counted, or it is OVER what it
      // was given (4.4): the engine stopped it for gas, a draw of the node
      // was more than it had left, or it ended, in whatever way, with
      // nothing left. Given one more than a limit, each of the three is so
      // exactly where the run used more than the limit. The Rust node's
      // `claim_run`.
      std::optional<claim_gas::Run> claimRun() const;
      // Draws `amount` from what a counted run has left, between two
      // entries of its code (while an instance runs the gas is the
      // instance's). A run that has less has none from here on, and is
      // refused as a run over its budget is (claim_gas::Refusal::runOver,
      // Cause::gas): the node's refusal and no abort of a service. Nothing
      // where no gas is counted. The Rust node's `draw`.
      void draw(unsigned __int128 amount);
      // The same without the refusal: false where the run had less (it has
      // none from here on), for the one place that has to say something
      // else first (a run that timed out, ExecutionContextWasmtime.cpp).
      bool pays(unsigned __int128 amount);
      // THE CACHE THE CODE THIS CONTEXT ENTERS IS COMPILED AND RUN ON: the
      // thread's own, or, for a run of verify code named by its hash that
      // is counted (countClaim), the cache of the engines that count a
      // claim's gas (WasmCache::claims), on which a run has the gas it was
      // given and no other.
      WasmCache codeCache() const;
      void execCalledAction(uint64_t callerFlags, const Action& act, ActionTrace& atrace);
      void execCalledAction(uint64_t      callerFlags,
                            const Action& act,
                            ActionTrace&  atrace,
                            CallFlags     flags);
      void execServe(const Action& act, ActionTrace& atrace);
      void execExport(std::string_view fn, const Action& action, ActionTrace& atrace);

      // The instance of the code `service` names in this execution, made
      // at its first use and kept under what names it.
      ExecutionContext& getExecutionContext(const Named& service);

      // The list this context was handed, in the listed mode
      // (DbMode::listed): the verify services of the consensus record a
      // producer's claim is checked under. The code of the claim and every
      // code it calls is asked of it before the store is (findCode).
      std::vector<BlockHeaderAuthAccount> listed;

      std::chrono::nanoseconds getBillableTime();

      // Stops the transaction's CPU budget while a service is compiled or its
      // compiled code is loaded: a node that already has the code must not
      // behave differently from one that does not. The budget runs again when
      // the returned object is destroyed.
      struct BillingPause
      {
         explicit BillingPause(TransactionContext& context);
         ~BillingPause();
         BillingPause(const BillingPause&) = delete;
         TransactionContext& context;
      };

      // The chain's debug status (doc/consensus/host-api.md, section 6):
      // the genesis record's in the genesis block, the status row's after
      // it.
      bool chainDebug();

      // Service code is about to be stored (a CodeByHashRow with vmType 0).
      // Runs the chain's admission rule (admitNativeWasm) under this
      // context's VM limits and throws its error if the code is not
      // admissible, which aborts the transaction. That part is billed: every
      // node does it at every such write, with or without a compiled module.
      // Then hands the code to the engine to compile ahead, with billing
      // paused: a node that already holds the module and one that compiles
      // it here bill the same and reach the same limit decision.
      //
      // When the compile happens is the node's rule (WasmCache): here if
      // nothing else applies; in the background when a block is applied;
      // waited for, up to a bound, in a speculative run; and never while a
      // producer runs a transaction from its queue, which is deferred
      // instead (BlockContext::deferUncompiledCode).
      // `local`: code of a node-local service, which may also import the
      // host functions of local services (localHostFunctions).
      void admitCode(const Checksum256&    hash,
                     std::span<const char> code,
                     std::uint8_t          vmVersion,
                     bool                  local = false);

      // For an engine adapter, with billing paused: this context is about to
      // execute code the engine has not compiled, in memory or stored.
      // `code` returns the wasm. Applies the same rule as admitCode. If it
      // returns, the adapter looks for the module again and compiles it
      // itself if it is still missing; if this run must not go on it throws.
      void codeNotCompiled(const Checksum256&                            hash,
                           std::uint8_t                                  vmVersion,
                           const std::function<std::span<const char>()>& code);

      // Set for the speculative run a node gives a transaction it receives
      // (BlockContext::callRun). The tester's speculative runs are known by
      // their DbMode.
      bool speculativeRun = false;
      // How long this run has waited, unbilled, for compiles that it started
      // itself. Never part of a trace or of what the transaction is billed:
      // it is what a node could charge whoever submitted the transaction
      // (BlockContext::callRun reports it).
      std::chrono::nanoseconds startedCompileTime{0};

      // Set watchdog timer; it will expire at startTime + serviceLoadTime + watchdogLimit.
      // This may be called multiple times with different limits; the most-recent limit applies.
      /// The VM limits this context executes services under.
      const VMOptions& vmOptions() const;
      void setWatchdog(RunClock::duration watchdogLimit);

      const WasmConfigRow& getWasmConfig() const;

      // Returns the alt stack for wasm execution.
      psizam::detail::stack_manager& getAltStack();

      void incCodeRef(const Checksum256& codeHash,
                      std::uint8_t       vmType,
                      std::uint8_t       vmVersion,
                      std::int64_t       delta);
      void incCodeRef(const auto& code, std::int64_t delta)
      {
         incCodeRef(code.codeHash, code.vmType, code.vmVersion, delta);
      }

     private:
      // A root action entered through `called`, after the execution's
      // limits were read.
      void execRootCalled(uint64_t callerFlags, const Action& action, ActionTrace& atrace);
      // A service's call in the run mode `verify` (CallFlags::runModeVerify)
      void execVerifyCall(const Action& asked, ActionTrace& atrace);
      friend struct VerifyCallOpen;
      void prepareCode(const Checksum256&                            hash,
                       std::uint8_t                                  vmVersion,
                       const std::function<std::span<const char>()>& code,
                       bool                                          written);
      std::unique_ptr<TransactionContextImpl> impl;
   };  // TransactionContext


   // Writes the failure in flight into a transaction's trace (call it in a
   // handler): the text, and who failed it (TransactionTrace::cause): the
   // node's cause for the failure (causeInFlight), or, where its place
   // gave none, 0 if the context the trace was of ended by a service's own
   // abort (its destructor marks the trace) and the node's (12) if not.
   // The Rust node's twin is `fail_trace` in psinode-native's error.rs.
   void failTrace(TransactionTrace& trace, std::string_view what);

   // ROOM FOR THE CODE A CLAIM NAMES, UNDER THE LIMITS FOR PROOFS
   // (doc/consensus/claims-build.md, 4.3, B2b): the node's own refusal
   // (Cause::node) of limits under which the count of a claim's check
   // has room for no code, in the words of that count. It reads the
   // limits and a constant of the node, and no byte of any code. Asked
   // once for a transaction with claims before any code of a claim is
   // looked for (BlockContext::beforeRuns); where a claim's code is then
   // run its count cannot fail for the code the claim names, and fails
   // only for a code that code calls. A block's write of the limits is
   // held to a floor of 1, so this refuses only a row put into a state by
   // hand: a second guard. The Rust node's check_room_for_claimed_code.
   void checkRoomForClaimedCode(const WasmConfigRow& limits);

   // The refusal of a run of verify code that used more than it was given:
   // the engine stopped it, or a draw of the node was more than it had
   // left (Cause::gas, claim_gas::Refusal::runOver). The Rust node's
   // `run_over`.
   [[noreturn]] void failClaimRunOver();
}  // namespace psibase
