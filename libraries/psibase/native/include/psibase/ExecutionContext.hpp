#pragma once
#include <chrono>
#include <cstddef>
#include <filesystem>
#include <functional>
#include <memory>
#include <optional>
#include <span>
#include <stdexcept>
#include <string_view>
#include <variant>
#include <vector>

#include <psibase/block.hpp>
#include <psibase/nativeTables.hpp>

namespace psibase
{
   struct Database;
   struct VMOptions;

   // Only useful for genesis
   void setCode(Database&          db,
                AccountNumber      service,
                uint8_t            vmType,
                uint8_t            vmVersion,
                std::uint32_t      inflatedSize,
                std::span<const char> code);

   /// What a WasmCache has done since it was created.
   struct WasmCacheStats
   {
      std::uint64_t compiled  = 0;  ///< modules compiled from wasm
      std::uint64_t loaded    = 0;  ///< modules taken from the artifact store
      std::uint64_t discarded = 0;  ///< stored artifacts that failed verification
      /// Of `compiled` and of `loaded`, the modules that do not fit a slot of
      /// the engine's instance pool and were taken by the engine without one
      /// (wasmtime; gofractally/psibase#2272).
      std::uint64_t compiledPoolless = 0;
      std::uint64_t loadedPoolless   = 0;
      /// Compiles that were abandoned in the compiler: a speculative run's,
      /// when the node's bound on it passed or the node stopped
      /// (gofractally/psibase#2267). Not in `compiled`. Counted by engines
      /// whose compiler can be stopped (wasmtime); 0 otherwise.
      std::uint64_t compilesAbandoned = 0;
      /// Speculative runs that were failed at once because a compile of the
      /// code they needed had just been abandoned at the bound
      /// (WasmCache::speculativeCompileRetry).
      std::uint64_t compilesNotRetried = 0;
   };

   class NativeAotCache;
   struct WasmCacheImpl;
   namespace vm
   {
      struct Cache;
      struct Engine;
   }  // namespace vm
   struct WasmCache
   {
      std::shared_ptr<WasmCacheImpl> impl;

      /// Compiled modules are kept between runs in the directory
      /// `nativeArtifactPath`; if it is empty, where a process that
      /// configures nothing keeps them (nativeAotCacheFromEnvironment).
      WasmCache(uint32_t cacheSize, const std::filesystem::path& nativeArtifactPath = {});
      /// Compiled modules are kept between runs in `artifacts`.
      WasmCache(uint32_t cacheSize, std::shared_ptr<NativeAotCache> artifacts);
      /// Tests only: the node's rule over an engine cache the caller made.
      WasmCache(const vm::Engine& engine, std::shared_ptr<vm::Cache> cache);
      /// A cache whose modules count gas, for what runs services under a
      /// gas limit (index threads 1 to 3). Gas is the engine's count of the
      /// wasm operators that run (wasmtime's fuel: one for each operator
      /// but nop, drop, block and loop, and one for each byte of a bulk
      /// memory operator), looked at where the engine looks at it (the head
      /// of a loop, the entry of a function): the vectors both nodes are
      /// held to are rust/node/psizam/tests/engine-data/gas-vectors.txt. A
      /// service entered through this cache has the gas its
      /// TransactionContext holds (TransactionContext::fuel) and stops
      /// when that is used up.
      ///
      /// Such a module is other code than any other cache makes of the
      /// same service: it is compiled by engines of its own and stored
      /// under a key of its own. Every other execution (transactions,
      /// proofs, queries) runs the code it always ran.
      ///
      /// Throws if the selected engine cannot count gas (only wasmtime can).
      static WasmCache metered(uint32_t                        cacheSize,
                               std::shared_ptr<NativeAotCache> artifacts = nullptr);
      /// Whether the modules of this cache count an index thread's gas
      /// (WasmCache::metered). A cache of a claim's run counts gas too and
      /// is not of this kind: isForClaims.
      bool isMetered() const;
      /// A cache whose modules count a claim's gas
      /// (doc/consensus/claims.md, section 7; doc/consensus/claims-build.md,
      /// 4.1): every operator the code executes counts, 1 or its weight,
      /// by the table of costs the node gives the engine
      /// (vm_wasmtime::claimOperatorCosts). The table, whole, is
      /// doc/consensus/vectors/claim-gas-costs.json, and what a run counts
      /// by it is held to doc/consensus/vectors/claim-gas-unit.json.
      ///
      /// Such a module is other code than any other cache makes of the
      /// same code, the cache of an index thread too: it is compiled by
      /// engines of its own, the only ones that are given a table, and
      /// kept under a key of its own, which holds the table.
      ///
      /// NO DOOR OF THE NODE RUNS A CLAIM THROUGH SUCH A CACHE YET: a
      /// claim's code runs on the engines that count nothing, as it did,
      /// unless its run was told to count
      /// (TransactionContext::countClaim, which only tests call).
      ///
      /// AN INSTANCE OF THESE ENGINES HAS NO GAS UNTIL IT IS GIVEN SOME
      /// (4.4, "The order of calls"): where the node makes one it sets it
      /// to none, and then to what the run states, if the run states an
      /// amount. So a run through such a cache that states none ends at
      /// once, in the module's start function too, and is not a run
      /// without a limit.
      ///
      /// Throws if the selected engine cannot count gas (only wasmtime can).
      static WasmCache forClaims(uint32_t                        cacheSize,
                                 std::shared_ptr<NativeAotCache> artifacts = nullptr);
      /// Whether the modules of this cache count a claim's gas
      /// (WasmCache::forClaims).
      bool isForClaims() const;
      /// THE CACHE A COUNTED RUN OF VERIFY CODE NAMED BY ITS HASH IS
      /// COMPILED AND RUN ON, whichever cache its thread has
      /// (doc/consensus/claims-build.md, 4.4): the engines that count a
      /// claim's gas, on which a run has the gas it was given and no
      /// other. A cache of those engines is its own. Made at the first
      /// call and kept for as long as this cache is; it holds `claimModules`
      /// modules in memory and has no store of artifacts on disk (the
      /// store a node was given is the other cache's: a node compiles
      /// verify code again after a restart). The Rust node's
      /// `WasmCache::claims`.
      ///
      /// Throws if the selected engine cannot count gas (only wasmtime can).
      WasmCache claims() const;
      /// How many modules the cache of `claims` keeps in memory: the verify
      /// code a chain's keys name is a handful.
      static constexpr std::uint32_t claimModules = 64;
      WasmCache(const WasmCache&);
      WasmCache(WasmCache&&);
      ~WasmCache();

      std::vector<std::span<const char>> span() const;

      /// Newly stored code: make it ready for the transaction that first
      /// executes it. wasmtime compiles here, before returning (or loads the
      /// stored artifact); LLVM AOT starts a compile in the background. Never
      /// throws: code that cannot be compiled is logged and is reported again
      /// by whatever executes it first.
      void compileAhead(const Checksum256&    hash,
                        std::span<const char> code,
                        const VMOptions&      options,
                        std::uint8_t          vmVersion);
      /// Returns once every compile started by compileAhead has finished.
      void finishCompiles();

      /// Whether the compiled module is in memory, ready to execute. Reported
      /// by engines that compile before the first execution (wasmtime, LLVM
      /// AOT). The JITs compile where the code is first executed and answer
      /// true for any code: there is never a compile to wait for. On them
      /// this says nothing about what the cache holds.
      bool           contains(const Checksum256& hash,
                              const VMOptions&   options,
                              std::uint8_t       vmVersion) const;
      WasmCacheStats stats() const;

      // When code is compiled, by what the node is doing (TransactionContext
      // applies this; gofractally/psibase#2256). The same on every engine;
      // only how long a compile takes differs.
      //
      //  - A speculative run compiles what it needs, on a compile thread, and
      //    waits for it. The compile is bounded by speculativeCompileWait(),
      //    counted from the moment it was started: when that passes the
      //    compile is abandoned (gofractally/psibase#2267) and every run
      //    waiting for it is given up. Nothing is kept of an abandoned
      //    compile, and it is no refusal: a block compiles the code to
      //    completion all the same.
      //
      //    This makes the bound a hard limit on what this node runs
      //    speculatively. Before compiles could be stopped, a run gave up
      //    and the compile finished, so that the transaction sent again
      //    found the module. Now code that this machine, under its present
      //    load, does not compile within the bound is abandoned at every
      //    attempt: it never passes a speculative run here, so this node
      //    never puts a transaction that deploys or calls it uncompiled into
      //    a block it produces (it still applies such a block made by
      //    another producer). The limit depends on the machine; the operator
      //    raises it with PSIBASE_SPECULATIVE_COMPILE_MS.
      //
      //    So that such code does not occupy a compile thread for the bound
      //    at every attempt, the node remembers for speculativeCompileRetry()
      //    that it abandoned the compile, and fails a run that needs the
      //    code at once. That memory is not a refusal either: it is not
      //    stored, and it goes when its time is up, when the bound is raised
      //    above the one the compile was abandoned at, and when a block (or
      //    anything else that compiles to completion) asks for the code.
      //  - A block producer running a transaction from its queue never
      //    compiles and never waits for a compile: if the module is missing
      //    the transaction is not in this block (mustDefer).
      //  - A node applying a block starts the compile and goes on; whatever
      //    executes the code first waits for it. Such a compile is never
      //    abandoned, however long it takes: if a speculative run's compile
      //    of the same code is in flight it is no longer bounded from then
      //    on, and if it was abandoned already it is run again.
      //  - Everything else (boot, the tester, callbacks, queries, signature
      //    verification) compiles where it needs the module, as before.
      //
      // Compiles in flight are counted, and a speculative run that would
      // start one beyond maxSpeculativeCompiles is refused. An abandoned
      // compile counts until its thread has returned from the compiler,
      // which is soon after but not at once.
      //
      // An engine whose compiler cannot be stopped (LLVM AOT) is the same
      // except that a compile whose bound has passed runs on to its end,
      // counted until then, and a later run finds the module.
      static constexpr std::size_t maxSpeculativeCompiles = 4;
      enum class CompileStart
      {
         ready,     ///< the module is in memory; nothing was started
         started,   ///< this call started a compile of the code
         inFlight,  ///< a compile of this code was queued or running already
         full,      ///< not started: maxSpeculativeCompiles are already in flight
         /// not started: a compile of the code was abandoned at the bound
         /// less than speculativeCompileRetry() ago
         notRetried,
      };
      /// Starts compiling the code on another thread, unless it is compiled
      /// or being compiled already, and returns. For what must have the
      /// module: the compile runs to completion.
      CompileStart compileInBackground(const Checksum256&    hash,
                                       std::span<const char> code,
                                       const VMOptions&      options,
                                       std::uint8_t          vmVersion);
      enum class CompileWait
      {
         finished,   ///< no compile of the code is in flight any more
         inFlight,   ///< one still is, and goes on
         abandoned,  ///< its bound passed and it was stopped; there is no module
      };
      /// What the node remembers of a compile it abandoned at the bound.
      struct CompileNotRetried
      {
         std::chrono::nanoseconds              bound;  ///< the bound it did not compile within
         std::chrono::system_clock::time_point at;     ///< when it was abandoned
         std::chrono::system_clock::time_point until;  ///< when it is compiled again
         std::chrono::steady_clock::time_point expires;  ///< `until`, on the clock that decides
      };
      struct SpeculativeCompile
      {
         CompileStart start;
         /// If nothing was started: `inFlight` for `full`, `abandoned` for
         /// `notRetried`.
         CompileWait wait;
         /// Set for `notRetried`.
         std::optional<CompileNotRetried> notRetried = {};
      };
      /// For a speculative run: starts a compile of the code unless one is
      /// in flight (or maxSpeculativeCompiles are: `full`), and waits for it
      /// for at most speculativeCompileWait().
      SpeculativeCompile compileForSpeculativeRun(const Checksum256&    hash,
                                                  std::span<const char> code,
                                                  const VMOptions&      options,
                                                  std::uint8_t          vmVersion);
      /// Returns true once no compile of this code is in flight; false if
      /// one still is after `limit`. Without a limit, waits, and the compile
      /// waited for is one that runs to completion.
      bool awaitCompile(const Checksum256&                      hash,
                        const VMOptions&                        options,
                        std::uint8_t                            vmVersion,
                        std::optional<std::chrono::nanoseconds> limit = {});
      /// For a block producer about to need this code in a transaction from
      /// its queue: true if the transaction must wait for a later block
      /// because the module is not compiled. A compile is then in flight
      /// (started here if none was). False if the module is there, or if
      /// the engine reports that a compile of it ended without one
      /// (vm::Cache::refused): the compiler refuses the code, which whatever
      /// executes it reports.
      bool mustDefer(const Checksum256&                           hash,
                     const std::function<std::span<const char>()>& code,
                     const VMOptions&                             options,
                     std::uint8_t                                 vmVersion);

      /// How long a speculative run's compile may take, and how long a run
      /// waits for one. Node-local: 5 s, or PSIBASE_SPECULATIVE_COMPILE_MS
      /// milliseconds.
      std::chrono::nanoseconds speculativeCompileWait() const;
      void                     setSpeculativeCompileWait(std::chrono::nanoseconds limit);
      /// For how long code whose compile was abandoned at the bound is not
      /// compiled again for a speculative run: a run that needs it fails at
      /// once, and its failure is nobody's compile time. Node-local: 10
      /// minutes, or PSIBASE_SPECULATIVE_COMPILE_RETRY_MS milliseconds; 0
      /// turns it off (every run compiles again, for the bound).
      std::chrono::nanoseconds speculativeCompileRetry() const;
      void                     setSpeculativeCompileRetry(std::chrono::nanoseconds period);

      /// For a node that is stopping: abandons, now, every compile in flight
      /// that a speculative run started, as if its bound had passed. The
      /// runs waiting for them are given up at once. Compiles a block needs
      /// are not touched, including one a speculative run started and a
      /// block has since come to need; the runs waiting for those stop
      /// waiting all the same. Destroying the last copy of the cache does the
      /// same before it waits for the compile threads.
      void abandonSpeculativeCompiles();

      /// Called, on a compile thread, each time the compiles started by
      /// compileInBackground have all finished: the moment a producer's
      /// deferred transactions can go ahead. Not called by an engine that
      /// compiles on threads of its own (LLVM AOT); there a deferred
      /// transaction waits for the next block. Clearing it returns once no
      /// call is in progress.
      void onCompilesFinished(std::function<void()> callback);

      /// Tests only: called on the thread about to compile a module from
      /// wasm, by engines that report compiles (wasmtime). Set before use.
      void setCompileHook(std::function<void(const Checksum256&)> hook);
   };

   // One slot of a context's pool: what a running service needs for its
   // linear memory, where the engine keeps that outside the instance. A
   // slot is a few words until a service runs in it; the engine's
   // reservation is made then and kept.
   //
   // One thread executes in a slot. Any thread may ask what it has
   // reserved (appendSpans): the slot shows a copy it keeps for that,
   // changed under the slot's own lock, which the executing thread takes
   // only when a reservation is made or replaced, never for a call.
   struct ExecutionMemoryImpl;
   struct ExecutionMemory
   {
      std::unique_ptr<ExecutionMemoryImpl> impl;

      ExecutionMemory();
      ExecutionMemory(ExecutionMemory&&);
      ~ExecutionMemory();

      // Any thread: the address ranges reserved in this slot.
      void appendSpans(std::vector<std::span<const char>>& out) const;
   };

   // The slots service instances are given: a fixed number
   // (WasmConfigRow::executionMemorySlots), made with the context and
   // never resized, so that nothing an execution does changes what
   // another thread reads (SharedState::linearMemorySpan).
   class ExecutionMemories
   {
     public:
      ExecutionMemories();
      ExecutionMemories(ExecutionMemories&&) noexcept;
      ExecutionMemories& operator=(ExecutionMemories&&) noexcept;
      ~ExecutionMemories();

      // No slots: moved from (a tester keeps the pools of its chains).
      bool             empty() const { return !slots; }
      std::size_t      size() const;
      ExecutionMemory& operator[](std::size_t i) { return slots[i]; }
      const ExecutionMemory& operator[](std::size_t i) const { return slots[i]; }

     private:
      std::unique_ptr<ExecutionMemory[]> slots;
   };

   struct TransactionContext;
   struct ActionContext;

   struct TimeoutException : std::exception
   {
      const char* what() const noexcept override { return "transaction timed out"; }
   };

   // The engine itself failed under a call into a service: it could not
   // make an instance (the module does not link, the pool has no free
   // slot), or it reported something that is neither a trap, a host
   // function's failure nor a missing export. Not what the code that ran
   // did, and not the same on every node. Thrown where the node has to
   // tell the two apart: for an index service (IndexThreads.hpp,
   // isNodeFailure). Everywhere else the engine's own exception goes on
   // as it is.
   struct EngineFailure : std::runtime_error
   {
      using std::runtime_error::runtime_error;
   };
   // The store failed under a read or a write of a row that a check made
   // (Database::storeFailed): the store's own exception, whatever its
   // type, with its text. Thrown where the node has to tell a failure of
   // its own from a check's answer and the Database the check ran on is
   // gone by then: ForkDb::verify.
   struct StoreFailure : std::runtime_error
   {
      using std::runtime_error::runtime_error;
   };
   // The exception in flight (call it in a handler), as an index thread
   // must see what a call into a service ended with: the engine's own
   // failure as EngineFailure, everything else as it is. A trap, a pointer
   // outside the service's memory and an export that is missing or is not
   // the function the node calls are what the code is or did; an exception
   // of a host function is neither the engine's nor changed here. (Of the
   // wasmtime engine: no other runs an index service.) ForkDb::verify
   // calls it too, for a verify service: there the node tells its own
   // failure from the service's answer.
   [[noreturn]] void rethrowForIndexThread();

   // WHAT NAMES THE CODE A RUN ENTERS (doc/consensus/claims-build.md, H.5,
   // "The key of a run's instances"): an account's number for code named
   // by an account, the 32-byte hash for code named by its hash. A run
   // keeps one instance for each, and whatever else it keeps for each code
   // it entered, under this. The two kinds never share a key: code named
   // by its hash has no account, and it shares no instance with an account
   // that holds code of that very hash. The Rust node's `Named`
   // (rust/node/psinode-native/src/execution_context.rs).
   using Named = std::variant<AccountNumber, Checksum256>;

   // The texts of doc/consensus/claims-build.md, H.3: a transaction's claim
   // names its checker by the hash of its code. The Rust node's, so that a
   // test of either node reads the same.
   inline constexpr std::string_view claimNamesNoCode = "a transaction's claim names no code";
   inline constexpr std::string_view claimCodeNotHeld =
       "the claim names code this chain does not hold";
   inline constexpr std::string_view claimNotAccepted = "the claim's code did not accept the proof";
   inline constexpr std::string_view verifyCallsNotHeld =
       "verify code calls code this chain does not hold";
   // The texts of 5.3 and 5.4 of the same notes, for a producer's claim:
   // the hash it names is not in the list the check was handed (P1), and
   // listed code calls a hash that is not (C1). Each is asked of the list
   // before the store is.
   inline constexpr std::string_view claimCodeNotListed =
       "a producer's claim names code the consensus does not list";
   inline constexpr std::string_view listedCallsNotListed =
       "listed verify code calls code that is not listed";
   // P2, and the same for a callee: the list has the hash and the state the
   // check was handed has no code of it. The node's own failure
   // (EngineFailure), which says nothing of a signature: an auth state is
   // made from headers that carried the code.
   inline constexpr std::string_view listedCodeNotInState =
       "the state a producer's claim is checked on holds no code of a hash its list has";

   // THE CODE A HASH NAMES (claims-build.md, H.3): the first row of stored
   // code, in the order of the keys, whose key is table 3, the hash and
   // vmType 0. What is given is the version that row is stored under, the
   // key's last byte, which decides nothing but where the bytes are read.
   // Nothing: the state holds no code of that hash. It is read from the
   // state every time, so that a node which has the module compiled and one
   // which has not agree. The Rust node's `code_of_hash`.
   std::optional<std::uint8_t> codeOfHash(Database& database, const Checksum256& codeHash);

   // V1 and V3 for the code a transaction's claim names, with the claim's
   // texts: made before the code is counted or loaded. The Rust node's
   // `check_claimed_code`.
   void checkClaimedCode(Database& database, const Checksum256& named);

   struct DbMode
   {
      bool isSubjective;
      bool isSync;
      bool sockets;
      bool verifyOnly;
      // The index thread the code runs on for an index request
      // (IndexThreads.hpp); none everywhere else. On thread n the code
      // reads and writes the events database of thread n and no other
      // database of the chain, and its host calls are held to
      // index_gas::rules.
      std::optional<std::uint8_t> indexThread = {};
      // Verify mode for a producer's claim: the checker is listed code of
      // the consensus record, and the context that runs it is handed the
      // record's list (TransactionContext::listed). The list is asked
      // before the store, for the claim's code and for every code it calls
      // (claims-build.md, 5.3, P1; 5.4, C1).
      bool listed = false;
      // Verify mode for a transaction's claim (and whatever else enters
      // code by its hash on the chain's own state): the code is found by
      // H.3 alone.
      constexpr bool verifyByHash() const { return verifyOnly && !listed; }
      // If true, a write session for the database is not required
      constexpr bool          isReadOnly() const { return !isSubjective && !isSync && !sockets; }
      static constexpr DbMode transaction() { return {false, true, true, false}; }
      // An index request on index thread `thread`: deterministic, and the
      // one mode in which an events database is written.
      static constexpr DbMode index(std::uint8_t thread)
      {
         return {false, true, false, false, thread};
      }
      static constexpr DbMode speculative() { return {false, true, false, false}; }
      static constexpr DbMode verify() { return {false, false, false, true}; }
      static constexpr DbMode verifyListed()
      {
         DbMode mode = verify();
         mode.listed = true;
         return mode;
      }
      static constexpr DbMode callback() { return {true, true, true, false}; }
      static constexpr DbMode rpc() { return {true, false, true, false}; }
      static constexpr DbMode from(RunMode mode)
      {
         switch (mode)
         {
            case RunMode::verify:
               return DbMode::verify();
            case RunMode::speculative:
               return DbMode::speculative();
            case RunMode::rpc:
               return DbMode::rpc();
            case RunMode::callback:
               return DbMode::callback();
            default:
               throw std::runtime_error("Unknown RunMode");
         }
      }
   };

   // What the run mode lets the running code do with a database: the one
   // rule, applied when a handle is opened (kvOpen) and at each use of it.
   // Throws with the reason if the access is refused.
   void checkDbAccess(const DbMode& dbMode, DbId db, bool isRead, bool isWrite);

   // Which code runs for what names it, the database its record is in, and
   // the version its stored row is under (for an account the row's own).
   struct CodeFound
   {
      CodeRow      code;
      DbId         db;
      std::uint8_t storedVersion;
   };
   // The one place that finds the code a run enters, for every engine.
   //
   // CODE NAMED BY ITS HASH (claims-build.md, H.3, H.5) has no account and
   // no flag: the row it runs by is made up here, with no number, and with
   // vmVersion 0, the strict profile, whatever version its row was stored
   // under.
   //
   // IN THE LISTED MODE THE LIST IS ASKED BEFORE THE STORE (5.3, P1; 5.4,
   // C1), for the code of a producer's claim and for every code it calls
   // (`called`), whatever state the check was handed: where the list lacks
   // the hash the signature is refused, in the words of each. The list has
   // it and the state has no code of it: the node's own failure (P2).
   //
   // No entry of a verify run names an account: each takes the hash out of
   // its action, by the library's one function. An account named there is
   // refused here, the lock behind them. The Rust node's `get_code`.
   CodeFound findCode(TransactionContext& transactionContext, const Named& named, bool called);

   struct ExecutionContextImpl;
   struct ExecutionContext
   {
      std::unique_ptr<ExecutionContextImpl> impl;

      // `called`: in a verify run, the code is one the code that was named
      // called.
      ExecutionContext(TransactionContext& transactionContext,
                       const VMOptions&    vmOptions,
                       ExecutionMemory&    memory,
                       const Named&        named,
                       bool                called);
      ExecutionContext(ExecutionContext&&);
      ~ExecutionContext();

      static constexpr auto callerSudo = static_cast<std::uint64_t>(1) << 62;
      static constexpr auto isLocal    = static_cast<std::uint64_t>(1) << 63;
      static_assert(((callerSudo | isLocal) & CodeRow::allFlags) == 0);

      static void registerHostFunctions();

      std::uint32_t remainingStack() const;

      void execProcessTransaction(ActionContext& actionContext);
      void execCalled(uint64_t callerFlags, ActionContext& actionContext);
      void execServe(ActionContext& actionContext);
      void exec(ActionContext& actionContext, std::string_view fn);

      // Cancel execution because of timeout; may be called from another thread
      void asyncTimeout();
   };

}  // namespace psibase
