#include <psibase/NativeFunctions.hpp>

#include <atomic>
#if defined(__APPLE__)
#include <pthread/qos.h>
#endif
#include <condition_variable>
#include <deque>
#include <future>
#include <chrono>
#include <map>
#include <optional>
#include <set>
#include <thread>
#include <boost/multi_index/key.hpp>
#include <boost/multi_index/ordered_index.hpp>
#include <boost/multi_index/sequenced_index.hpp>
#include <boost/multi_index_container.hpp>
#include <mutex>
#include <psibase/ActionContext.hpp>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/NativeAotCache.hpp>
#include <psibase/NativeHostFunctions.hpp>
#include <psibase/db.hpp>
#include <psibase/finally.hpp>
#include <psibase/NativeVM.hpp>
#include <psibase/VmEngine.hpp>
#include <psizam/debug/debug.hpp>

// This file is one engine per psizam profile. A build with several engines
// compiles it once for each, so everything in it lives in the namespace of the
// profile it was compiled for.
#if defined(PSIBASE_VM_ADAPTER_JIT1)
#define PSIBASE_VM_ENGINE_NS vm_jit1
#define PSIBASE_VM_ENGINE_NAME "jit1"
#elif defined(PSIBASE_VM_ADAPTER_JIT2)
#define PSIBASE_VM_ENGINE_NS vm_jit2
#define PSIBASE_VM_ENGINE_NAME "jit2"
#elif defined(PSIBASE_VM_LLVM_AOT)
#define PSIBASE_VM_ENGINE_NS vm_llvm_aot
#define PSIBASE_VM_ENGINE_NAME "llvm-aot"
#elif defined(PSIBASE_VM_JIT2)
#define PSIBASE_VM_ENGINE_NS vm_jit2
#define PSIBASE_VM_ENGINE_NAME "jit2"
#elif defined(PSIBASE_VM_JIT1)
#define PSIBASE_VM_ENGINE_NS vm_jit1
#define PSIBASE_VM_ENGINE_NAME "jit1"
#else
#error A psizam profile must be selected for this engine
#endif

namespace bmi = boost::multi_index;

using std::span;
namespace dwarf = psizam::debug;

namespace psibase::PSIBASE_VM_ENGINE_NS
{
   struct ExecutionContextImpl;
   using rhf_t  = psizam::registered_host_functions<ExecutionContextImpl>;
   using impl_t = NativeVM;
   using backend_t =
       psizam::backend<rhf_t, impl_t, NativeVMOptions, psizam::debug::debug_instr_map>;

   // Rethrow with detailed info, and with the node's cause for what the
   // engine says by its type (psibase/Failure.hpp). `other` is the cause of
   // what has no type of its own: a trap where a service ran, the code
   // where it was being parsed.
   template <typename F>
   void rethrowVMExcept(F f, Cause other = Cause::trap)
   {
      try
      {
         f();
      }
      catch (const psizam::exception& e)
      {
         // The system refused a memory its mapping or a change of
         // protection: the node's failure, not the service's
         // (vm::memoryReservationFailed). What a service asks for beyond
         // its limits is refused in other words.
         if (dynamic_cast<const psizam::wasm_bad_alloc*>(&e) &&
             vm::isReservationFailure(e.detail()))
            vm::memoryReservationFailed(e.detail());
         // These two are the host API's own texts, the same on every
         // engine: nothing is put before them.
         if (dynamic_cast<const psizam::wasm_host_memory_exception*>(&e))
            fail(Cause::argument, e.detail());
         if (dynamic_cast<const psizam::wasm_stack_overflow_exception*>(&e))
            fail(Cause::stack, e.detail());
         const auto text = std::string(e.what()) + ": " + e.detail();
         // The engine's own failure says nothing of the code that ran
         if (dynamic_cast<const psizam::wasm_engine_exception*>(&e))
            fail(Cause::node, text);
         fail(other, text);
      }
   }

   struct BackendEntry
   {
      Checksum256                hash;
      VMOptions                  vmOptions;
      // Code under different versions compiles differently from the same bytes.
      std::uint8_t               vmVersion = 0;
      std::unique_ptr<backend_t>                    backend;
      std::shared_ptr<dwarf::debugger_registration> debug;
      // The module's entry points, checked to have their fixed signatures
      // when the backend was made: the service is entered by these function
      // indices (gofractally/psibase#2261).
      NativeEntryPoints                             entryPoints;

      auto byHash() const { return std::tie(hash, vmOptions, vmVersion); }
   };

   struct ByAge;
   struct ByHash;

   using BackendContainer = bmi::multi_index_container<
       BackendEntry,
       bmi::indexed_by<bmi::sequenced<bmi::tag<ByAge>>,
                       bmi::ordered_non_unique<bmi::tag<ByHash>, bmi::key<&BackendEntry::byHash>>>>;

   struct WasmCacheImpl : vm::Cache
   {
      mutable std::mutex mutex;
      uint32_t           cacheSize;
      BackendContainer   backends;
      std::shared_ptr<NativeAotCache> nativeArtifacts;

      WasmCacheImpl(uint32_t cacheSize, std::shared_ptr<NativeAotCache> artifacts)
          : cacheSize{cacheSize},
            nativeArtifacts(artifacts ? std::move(artifacts) : nativeAotCacheFromEnvironment())
      {
      }

      // Compiling a service to native code takes seconds. It starts when the
      // code is stored, on these threads, so it overlaps the rest of the
      // transaction that installed it and other compiles. The first execution
      // waits for it; it never runs the service on another engine instead.
      using PendingKey = std::tuple<Checksum256, VMOptions, std::uint8_t>;
      struct Job
      {
         PendingKey                 key;
         std::vector<std::uint8_t>  code;
         std::promise<void>         done;
      };
      static constexpr std::size_t           maxQueuedCompiles = 256;
      std::condition_variable                jobReady;
      std::condition_variable                compilesIdle;
      std::deque<Job>                        jobs;
      std::map<PendingKey, std::shared_future<void>> pending;
      std::vector<std::thread>               workers;
      bool                                   stopping = false;

      ~WasmCacheImpl()
      {
         {
            std::lock_guard lock{mutex};
            stopping = true;
         }
         jobReady.notify_all();
         for (auto& worker : workers)
            worker.join();
      }

      void compileAhead(const Checksum256&    hash,
                        std::span<const char> code,
                        const VMOptions&      options,
                        std::uint8_t          vmVersion) override;
      std::vector<std::span<const char>> span() const override;
      void                               runCompiles();
      void                               finishCompiles() override
      {
         std::unique_lock lock{mutex};
         compilesIdle.wait(lock, [&] { return pending.empty(); });
      }

      // What WasmCache needs for the node's rule of when code is compiled
      // (VmEngine.hpp, gofractally/psibase#2256). Added for that rule and
      // NOT RUN: LLVM AOT is not built where this was written.
      //
      // Code this cache has made a backend for since the process started.
      // A backend is checked out of `backends` while a transaction runs it,
      // so `backends` alone would report popular code as missing.
      std::set<PendingKey> known;
      // Code a compile thread took and made no backend for: the compiler
      // threw, or the code carries debug information, which only the first
      // execution compiles. Recorded by the thread when the job ends, under
      // `mutex`; removed where a backend of the code is added. This is what
      // keeps a producer from deferring such code until its transaction
      // expires (vm::Cache::refused). NOT RUN, as above.
      vm::RefusedCode<PendingKey> refusedCode;
#if defined(PSIBASE_VM_LLVM_AOT)
      bool compilesInBackground() const override { return true; }
      bool refused(const Checksum256& hash,
                   const VMOptions&   options,
                   std::uint8_t       vmVersion) const override
      {
         std::lock_guard lock{mutex};
         return refusedCode.contains(PendingKey{hash, options, vmVersion});
      }
      bool contains(const Checksum256& hash,
                    const VMOptions&   options,
                    std::uint8_t       vmVersion) const override
      {
         std::lock_guard lock{mutex};
         return known.contains(PendingKey{hash, options, vmVersion});
      }
      // The timed form of awaitCompile below. It never takes a queued
      // compile over: the caller is not going to compile.
      bool awaitCompile(const Checksum256&                      hash,
                        const VMOptions&                        options,
                        std::uint8_t                            vmVersion,
                        std::optional<std::chrono::nanoseconds> limit) override
      {
         if (!limit)
         {
            awaitCompile(hash, options, vmVersion);
            return true;
         }
         std::shared_future<void> done;
         {
            std::lock_guard lock{mutex};
            auto            it = pending.find(PendingKey{hash, options, vmVersion});
            if (it == pending.end())
               return true;
            done = it->second;
         }
         return done.wait_for(*limit) == std::future_status::ready;
      }
      std::size_t compilesInFlight() const override
      {
         std::lock_guard lock{mutex};
         return pending.size();
      }
#else
      // The JITs compile in milliseconds where the code is first executed:
      // there is never a compile to wait for or to keep a producer from.
      bool contains(const Checksum256&, const VMOptions&, std::uint8_t) const override
      {
         return true;
      }
#endif

      // Blocks until a compile started for this code, if any, has finished.
      void awaitCompile(const Checksum256& hash, const VMOptions& options, std::uint8_t vmVersion)
      {
         std::shared_future<void> done;
         {
            std::lock_guard lock{mutex};
            auto            it = pending.find(PendingKey{hash, options, vmVersion});
            if (it == pending.end())
               return;
            // Still queued behind other code: the caller needs it now, and
            // compiles it itself rather than waiting for a free thread.
            for (auto job = jobs.begin(); job != jobs.end(); ++job)
            {
               if (job->key == it->first)
               {
                  job->done.set_value();
                  jobs.erase(job);
                  pending.erase(it);
                  compilesIdle.notify_all();
                  return;
               }
            }
            done = it->second;
         }
         done.wait();
      }

      void add(BackendEntry&& entry)
      {
         std::lock_guard<std::mutex> lock{mutex};
         auto&                       ind = backends.get<ByAge>();
         if (entry.backend)
            refusedCode.erase(PendingKey{entry.hash, entry.vmOptions, entry.vmVersion});
         ind.push_back(std::move(entry));
         while (ind.size() > cacheSize)
            ind.pop_front();
      }

      BackendEntry get(const Checksum256& hash, const VMOptions& vmOptions, std::uint8_t vmVersion)
      {
         BackendEntry                result{hash, vmOptions, vmVersion};
         std::lock_guard<std::mutex> lock{mutex};
         auto&                       ind = backends.get<ByHash>();
         auto                        it  = ind.find(std::tie(hash, vmOptions, vmVersion));
         if (it == ind.end())
            return result;
         ind.modify(it, [&](auto& x) { result = std::move(x); });
         ind.erase(it);
         result.backend->get_module().allocator.enable_code(impl_t::is_jit);
         return result;
      }
   };

   void WasmCacheImpl::compileAhead(const Checksum256&    hash,
                                    std::span<const char> code,
                                    const VMOptions&      options,
                                    std::uint8_t          vmVersion)
   {
#if defined(PSIBASE_VM_LLVM_AOT)
      if (!nativeFloatProfile(vmVersion))
         return;
      std::lock_guard lock{mutex};
      PendingKey      key{hash, options, vmVersion};
      if (stopping || jobs.size() >= maxQueuedCompiles || pending.contains(key) ||
          backends.get<ByHash>().find(std::tie(hash, options, vmVersion)) !=
              backends.get<ByHash>().end())
         return;
      Job job{key, {code.begin(), code.end()}, {}};
      pending.emplace(key, job.done.get_future().share());
      // Smallest first: compile time grows with size, and one large service
      // would otherwise hold a thread while many small ones wait behind it.
      auto position = std::find_if(jobs.begin(), jobs.end(), [&](const Job& queued)
                                   { return queued.code.size() > job.code.size(); });
      jobs.insert(position, std::move(job));
      const auto        cores  = std::thread::hardware_concurrency();
      const std::size_t wanted = std::clamp<std::size_t>(cores > 2 ? cores - 2 : 1, 1, 16);
      if (workers.size() < wanted && workers.size() < jobs.size())
         workers.emplace_back([this] { runCompiles(); });
      jobReady.notify_one();
#endif
   }

   void WasmCacheImpl::runCompiles()
   {
#if defined(__APPLE__)
      // Execution is waiting on these threads; without a class they are
      // scheduled as background work on the efficiency cores.
      pthread_set_qos_class_self_np(QOS_CLASS_USER_INITIATED, 0);
#endif
      for (;;)
      {
         std::unique_lock lock{mutex};
         jobReady.wait(lock, [&] { return stopping || !jobs.empty(); });
         if (stopping)
         {
            // Release anything still waiting; it compiles for itself.
            for (auto& job : jobs)
               job.done.set_value();
            jobs.clear();
            pending.clear();
            compilesIdle.notify_all();
            return;
         }
         Job job = std::move(jobs.front());
         jobs.pop_front();
         lock.unlock();
         bool made = false;
         try
         {
            // Code that fails here fails the same way, with its error
            // reported, when a transaction first executes it.
            const auto& [hash, limits, vmVersion] = job.key;
            NativeVMOptions options{limits, nativeArtifacts, vmVersion};
            validateNativeWasm(job.code, options);
            psizam::debug::binary::input_stream stream{
                reinterpret_cast<const char*>(job.code.data()), job.code.size()};
            if (!dwarf::has_debug_info(stream))
            {
               BackendEntry entry{hash, limits, vmVersion};
               entry.backend = std::make_unique<backend_t>(job.code, nullptr, options);
               entry.entryPoints = nativeEntryPoints(entry.backend->get_module());
               entry.debug   = dwarf::register_with_debugger(entry.backend->get_module());
               add(std::move(entry));
               std::lock_guard known_lock{mutex};
               known.insert(job.key);
               made = true;
            }
         }
         catch (...)
         {
         }
         lock.lock();
         // Before the key leaves `pending`: whoever then finds no compile
         // in flight finds the outcome.
         if (!made)
            refusedCode.record(job.key);
         pending.erase(job.key);
         lock.unlock();
         job.done.set_value();
         compilesIdle.notify_all();
      }
   }

   std::vector<std::span<const char>> WasmCacheImpl::span() const
   {
      std::vector<std::span<const char>> result;
      std::lock_guard                    lock{mutex};
      for (const auto& backend : backends)
      {
         auto& alloc = backend.backend->get_module().allocator;
         if (alloc._base)
            result.push_back({alloc._base, alloc._capacity});
         auto code = alloc.get_code_span();
         if (!code.empty())
            result.push_back({reinterpret_cast<const char*>(code.data()), code.size()});
      }
      return result;
   }

   struct ExecutionMemoryImpl : vm::Memory
   {
      psizam::wasm_allocator wa;
      std::span<const char>  span() const override { return wa.span(); }
   };

   // TODO: debugger
   struct ExecutionContextImpl : NativeFunctions, vm::Context
   {
      WasmCacheImpl&                                wasmCache;
      NativeVMOptions                               vmOptions;
      psizam::wasm_allocator&                       wa;
      vm::Memory&                                   memory;
      BackendEntry                                  backend;
      std::shared_ptr<dwarf::debugger_registration> dbg;
      std::atomic<bool>                             timedOut    = false;
      bool                                          initialized = false;
      // The module's start function or its `start` export is running
      bool                                          initializing = false;

      ExecutionContextImpl(TransactionContext&  transactionContext,
                           const VMOptions&     vmOptions,
                           ExecutionMemoryImpl& memory,
                           WasmCacheImpl&       wasmCache,
                           AccountNumber        service)
          : NativeFunctions{transactionContext.blockContext.db, transactionContext,
                            transactionContext.dbMode},
            wasmCache{wasmCache},
            vmOptions{vmOptions, wasmCache.nativeArtifacts},
            wa{memory.wa},
            memory{memory}
      {
         // What a host function reaches of the instance that called it
         // (NativeFunctions.hpp): its memory as it is now, its
         // psibase_alloc, and the stack budget the export runs on.
         callerMemory = +[](NativeFunctions& self) -> std::span<char>
         {
            auto* base =
                static_cast<ExecutionContextImpl&>(self).backend.backend->get_context().linear_memory();
            return {base, static_cast<std::size_t>(psizam::detail::host_memory_size(base))};
         };
         callerAlloc = +[](NativeFunctions& self, std::uint32_t size)
         { return static_cast<ExecutionContextImpl&>(self).alloc(size); };
         setRemainingStack = +[](NativeFunctions& self, std::uint32_t stack)
         {
            static_cast<ExecutionContextImpl&>(self).backend.backend->get_context().set_max_call_depth(
                stack);
         };
         auto [ca, db] = getCode(service);

         code   = std::move(ca);
         // The two handles the instance starts with, before any of its code
         // runs: they follow from the account of its code row and the run
         // mode it is made in (doc/consensus/host-api.md, "The two handles
         // a service starts with").
         buckets = BucketSet::startingWith(
             startingHandles(code.codeNum, transactionContext.dbMode));
         // The code itself is read only to compile it. It is hundreds of
         // kilobytes, and a context is created for every service a
         // transaction touches; reading and unpacking it each time, to then
         // take the compiled module from the cache, was a fifth of the time
         // a transfer spent in the chain. The record must still exist, so
         // that a node with the module cached and one without agree.
         const auto codeRecord =
             psio::encode(psio::key{}, codeByHashKey(code.codeHash, code.vmType, code.vmVersion));
         check(database.kvContains(db, codeRecord), Cause::code, "service code record is missing");
         std::optional<CodeByHashRow> c;
         auto                         loadCode = [&]
         {
            if (!c)
            {
               c = database.kvGet<CodeByHashRow>(
                   db, codeByHashKey(code.codeHash, code.vmType, code.vmVersion));
               check(c.has_value(), Cause::code, "service code record is missing");
               // The row holds the module compressed; it was held to its
               // stated size when it was written. From here on `c->code`
               // is the module, which is what is admitted and compiled.
               c->code = storedCodeModule(c->code, c->inflatedSize);
            }
         };
         check(code.vmType == 0, Cause::code, "vmType is not 0");
         // The version a service was deployed under selects the execution
         // policy its code keeps until it is next deployed.
         auto profile = nativeFloatProfile(code.vmVersion);
         check(profile.has_value(), Cause::code, "vmVersion is not supported");
         this->vmOptions.float_profile = *profile;
         if (transactionContext.dbMode.verifyOnly)
         {
            check(code.flags & CodeRow::isVerify, Cause::refused,
                  "service account " + service.str() + " cannot be used in verify mode");
            // Ignore all other flags
            code.flags &= CodeRow::isVerify;
         }
         rethrowVMExcept(
             [&]
             {
                auto& cache = wasmCache;
                backend = cache.get(code.codeHash, vmOptions, code.vmVersion);
                // Waiting for a compile in flight, or compiling here, is not
                // billed to the transaction.
                //
                // NOT VERIFIED ON JIT1 OR JIT2: this file serves the psizam
                // engines (JIT2, LLVM AOT, JIT1). The watchdog-only CPU budget
                // changed the order here (cache first, pause only on a miss)
                // and the trace timing below. It was qualified on wasmtime;
                // LLVM AOT has since passed the native and end-to-end suites
                // on x86-64 Linux. A node built on JIT1 or JIT2 has not been
                // run (gofractally/psibase#2228): run their suites before
                // relying on one.
                std::optional<TransactionContext::BillingPause> unbilled;
                if (!backend.backend)
                {
                   unbilled.emplace(transactionContext);
                   // The node's rule for a module that is missing, the same
                   // on every engine: a producer's queued transaction is
                   // deferred here, a speculative run waits up to its bound.
                   transactionContext.codeNotCompiled(
                       code.codeHash, code.vmVersion,
                       [&]
                       {
                          loadCode();
                          return std::span<const char>(
                              reinterpret_cast<const char*>(c->code.data()), c->code.size());
                       });
                   cache.awaitCompile(code.codeHash, vmOptions, code.vmVersion);
                   backend = cache.get(code.codeHash, vmOptions, code.vmVersion);
                }
                if (!backend.backend)
                {
                   loadCode();
                   refusalIsCode([&] { validateNativeWasm(c->code, this->vmOptions); });
                   psizam::debug::binary::input_stream s{
                       reinterpret_cast<const char*>(c->code.data()), c->code.size()};
                   if (dwarf::has_debug_info(s))
                   {
                      psizam::debug::debug_instr_map debug;
                      backend.backend =
                          std::make_unique<backend_t>(c->code, nullptr, this->vmOptions, debug);
                      auto info     = dwarf::get_info_from_wasm(s);
                      backend.debug = dwarf::register_with_debugger(
                          info, debug.locs, backend.backend->get_module(), s);
                   }
                   else
                   {
                      backend.backend =
                          std::make_unique<backend_t>(c->code, nullptr, this->vmOptions);
                      backend.debug = dwarf::register_with_debugger(backend.backend->get_module());
                   }
                   // The same rule as when the code was stored.
                   backend.entryPoints = refusalIsCode(
                       [&] { return nativeEntryPoints(backend.backend->get_module()); });
                   std::lock_guard known_lock{cache.mutex};
                   cache.known.insert(
                       WasmCacheImpl::PendingKey{code.codeHash, vmOptions, code.vmVersion});
                }
             },
             // (what the parser refuses is the code's)
             Cause::code);
         hasAlloc = backend.entryPoints.alloc.has_value();
      }

      ~ExecutionContextImpl()
      {
         wasmCache.add(std::move(backend));
      }

      psizam::detail::stack_manager& getAltStack() { return transactionContext.getAltStack(); }

      std::pair<CodeRow, DbId> getCode(AccountNumber service)
      {
         if (dbMode.isSubjective)
         {
            // Check subjective first, then objective
            auto ca = database.kvGet<CodeRow>(DbId::nativeSubjective, codeKey(service));
            if (ca.has_value() && ca->codeHash != Checksum256{})
            {
               ca->flags &= CodeRow::localServiceFlags;
               ca->flags |= ExecutionContext::isLocal;
               return {std::move(*ca), DbId::nativeSubjective};
            }
         }
         // Use objective service
         auto ca = database.kvGet<CodeRow>(DbId::native, codeKey(service));
         check(ca.has_value(), Cause::code, "unknown service account: " + service.str());
         check(ca->codeHash != Checksum256{}, Cause::code, "service account has no code");
         ca->flags &= CodeRow::chainServiceFlags;
         return {std::move(*ca), DbId::native};
      }

      void init()
      {
         rethrowVMExcept(
             [&]
             {
                // auto startTime = std::chrono::steady_clock::now();
                backend.backend->set_wasm_allocator(&wa);
                // (Initializing may map the memory anew, for a service
                // with a 16-bit memory or after one: what other threads
                // are shown of the slot is brought up to date whether or
                // not it succeeds.)
                auto shown = psibase::finally{[&] { memory.spanChanged(); }};
                initializing = true;
                auto done    = psibase::finally{[&] { initializing = false; }};
                backend.backend->initialize(getAltStack(), this);
                // A module without `start` is initialised
                if (backend.entryPoints.start)
                   backend.backend->call_by_index(getAltStack(), *this, *backend.entryPoints.start,
                                                  currentActContext->action.service.value);
                initialized = true;
                // auto us     = std::chrono::duration_cast<std::chrono::microseconds>(
                //     std::chrono::steady_clock::now() - startTime);
                // std::cout << "init:   " << us.count() << " us\n";
             });
      }

      // The time an action took, for its trace: elapsed time on the monotonic
      // clock, read without a system call. It is the clock the transaction's
      // limit and its bill use (RunClock).
      struct RecordActionTime
      {
         explicit RecordActionTime(ActionContext& actionContext) : actionContext(actionContext) {}
         ~RecordActionTime()
         {
            if (actionContext.transactionContext.tracing)
               actionContext.actionTrace.totalTime = std::chrono::steady_clock::now() - start;
         }
         ActionContext& actionContext;
         // Only a trace wants the time: without one the clock is not read
         std::chrono::steady_clock::time_point start =
             actionContext.transactionContext.tracing ? std::chrono::steady_clock::now()
                                                      : std::chrono::steady_clock::time_point{};
      };

      // Enters the service through one of its entry points. Where the
      // module exports it, admission recorded its function index and checked
      // its signature (NativeEntryPoints), so the call goes by index and the
      // export list is not scanned for the name. Where it does not, the
      // failure is the code's, in the words every engine has for it.
      template <typename... Args>
      void enter(const std::optional<std::uint32_t>& index, std::string_view name, Args... args)
      {
         if (!index)
            fail(Cause::code, "no callable export named " + std::string(name));
         backend.backend->call_by_index(getAltStack(), *this, *index, args...);
      }

      // The instance's psibase_alloc(size): where it made room for `size`
      // bytes. The pointer is the instance's word; whoever writes there
      // compares the range with the memory first. The instance may be in
      // the middle of a host call (the alloc form of a destination): this
      // runs on what is set of its stack.
      std::uint32_t alloc(std::uint32_t size)
      {
         std::uint32_t result = 0;
         rethrowVMExcept(
             [&]
             {
                auto& vmContext = backend.backend->get_context();
                auto  returned  = vmContext.template execute<backend_t::tc_t>(
                    getAltStack(), static_cast<void*>(this),
                    psizam::detail::interpret_visitor(vmContext), *backend.entryPoints.alloc, size);
                result = returned->to_ui32();
             });
         return result;
      }

      // The arguments of an entry, where the instance's psibase_alloc makes
      // room for them (doc/consensus/host-api.md, section 3). Of no
      // arguments nothing is placed and nothing is called: the pointer is
      // 0. The export runs inside the entry's one stack charge, and is not
      // the alloc of a host call: it may call the host.
      std::uint32_t placed(std::span<const char> args)
      {
         if (args.empty())
            return 0;
         if (!backend.entryPoints.alloc)
            fail(Cause::code, "no callable export named psibase_alloc");
         // (an index service pays for the bytes: no psizam engine runs one)
         chargeBytes(args.size());
         const auto ptr    = alloc(static_cast<std::uint32_t>(args.size()));
         const auto memory = callerMemory(*this);
         if (ptr > memory.size() || args.size() > memory.size() - ptr)
            fail(Cause::alloc, "psibase_alloc returned a range outside the memory");
         std::memcpy(memory.data() + ptr, args.data(), args.size());
         return ptr;
      }

      // An entry that takes only where its bytes are: serve,
      // processTransaction, and x-http's recv and close. (The arguments are
      // placed before the entry is looked for, as the Rust node does: which
      // of the two a module lacks is told the same.)
      void enterWithBytes(const std::optional<std::uint32_t>& index,
                          std::string_view                    name,
                          const Action&                       action)
      {
         const auto ptr = placed(action.rawData);
         enter(index, name, ptr, static_cast<std::uint32_t>(action.rawData.size()));
      }

      template <typename F>
      void run(ActionContext& actionContext, F f)
      {
         // A call that comes back into the service while its start function
         // or its `start` export runs would initialise the instance again
         // under the running one. No service does it; it is refused, in the
         // Rust node's words.
         check(!initializing, Cause::code, "service was called while it was being initialized");
         auto prev         = currentActContext;
         currentActContext = &actionContext;
         auto& vmContext = backend.backend->get_context();
         const auto previousStack = vmContext.get_remaining_call_depth();
         auto restore = psibase::finally{[&] {
            currentActContext = prev;
            vmContext.set_max_call_depth(previousStack);
         }};
         RecordActionTime timer{actionContext};
         try
         {
            backend.backend->get_context().set_max_call_depth(
                actionContext.transactionContext.remainingStack);
            if (!initialized)
               init();
            rethrowVMExcept(f);
         }
         catch (const accounting::Cancelled&)
         {
            // A synchronous storage check can observe expiry before the
            // watchdog thread has delivered asyncTimeout to this VM.
            throw TimeoutException{};
         }
         catch (...)
         {
            if (timedOut)
               throw TimeoutException{};
            throw;
         }
      }

      void onTransferControl(std::uint64_t callerFlags)
      {
         transactionContext.importedHandles.clear();
         std::swap(transactionContext.exportedHandles, transactionContext.importedHandles);
      }

      void rebind(ExecutionContext* self) override { currentExecContext = self; }
      std::uint32_t remainingStack() const override;
      void          execProcessTransaction(ActionContext& actionContext) override;
      void          execCalled(uint64_t callerFlags, ActionContext& actionContext) override;
      void          execServe(ActionContext& actionContext) override;
      void          exec(ActionContext& actionContext, std::string_view fn) override;
      void          asyncTimeout() override;
   };  // ExecutionContextImpl

   static void registerHostFunctions()
   {
      // The list every engine registers and admission checks imports
      // against (NativeHostFunctions.hpp).
#define PSIBASE_HOST_FUNCTION(name) rhf_t::add<&ExecutionContextImpl::name>("env", #name);
      PSIBASE_ALL_HOST_FUNCTIONS(PSIBASE_HOST_FUNCTION)
#undef PSIBASE_HOST_FUNCTION
      // What was registered is exactly the admission table, or the node
      // does not start.
      auto& registered = rhf_t::mappings::get();
      for (const auto& [import, index] : registered.named_mapping)
         checkNativeHostFunction(PSIBASE_VM_ENGINE_NAME, import.second,
                                 registered.host_functions[index].params,
                                 registered.host_functions[index].ret);
      checkNativeHostFunctionCount(PSIBASE_VM_ENGINE_NAME, registered.named_mapping.size());
   }

   std::uint32_t ExecutionContextImpl::remainingStack() const
   {
      return backend.backend->get_context().get_remaining_call_depth();
   }

   void ExecutionContextImpl::execProcessTransaction(ActionContext& actionContext)
   {
      run(actionContext, [&] {  //
         enterWithBytes(backend.entryPoints.processTransaction, "processTransaction",
                        actionContext.action);
      });
   }

   void ExecutionContextImpl::execCalled(uint64_t callerFlags, ActionContext& actionContext)
   {
      onTransferControl(callerFlags);
      auto cleanup = psibase::finally{[&] { onTransferControl(callerFlags); }};

      if ((callerFlags & (ExecutionContext::callerSudo | ExecutionContext::isLocal)) ==
          ExecutionContext::callerSudo)
      {
         check((code.flags & (ExecutionContext::isLocal | CodeRow::isReplacement)) !=
                   ExecutionContext::isLocal,
               Cause::refused, "on-chain service cannot sudo when calling a node-local service");
      }

      run(actionContext, [&] {  //
         const auto& action = actionContext.action;
         const auto  ptr    = placed(action.rawData);
         enter(backend.entryPoints.called, "called", action.sender.value, action.service.value,
               action.method.value, ptr, static_cast<std::uint32_t>(action.rawData.size()));
      });
   }

   void ExecutionContextImpl::execServe(ActionContext& actionContext)
   {
      run(actionContext, [&] {  //
         enterWithBytes(backend.entryPoints.serve, "serve", actionContext.action);
      });
   }

   void ExecutionContextImpl::exec(ActionContext& actionContext, std::string_view fn)
   {
      run(actionContext, [&] {  //
         // An export entered by name is x-http's recv or close, which take
         // their bytes as every entry does, or a callback that takes
         // nothing and returns nothing.
         if (fn == "recv")
            return enterWithBytes(backend.entryPoints.recv, fn, actionContext.action);
         if (fn == "close")
            return enterWithBytes(backend.entryPoints.close, fn, actionContext.action);
         const auto& module = backend.backend->get_module();
         for (const auto& exported : module.exports)
         {
            if (exported.kind != psizam::external_kind::Function ||
                fn != std::string_view(reinterpret_cast<const char*>(exported.field_str.data()),
                                       exported.field_str.size()))
               continue;
            const auto& type = module.get_function_type(exported.index);
            if (!type.param_types.empty() || !type.return_types.empty())
               fail(Cause::code,
                    "export " + std::string(fn) + " does not have the requested signature");
            backend.backend->call_by_index(getAltStack(), *this, exported.index);
            return;
         }
         fail(Cause::code, "no callable export named " + std::string(fn));
      });
   }

   void ExecutionContextImpl::asyncTimeout()
   {
      timedOut = true;
      backend.backend->get_module().allocator.disable_code();
   }

   const vm::Engine& engine()
   {
      static const vm::Engine result{
          PSIBASE_VM_ENGINE_NAME,
          &registerHostFunctions,
          +[](std::uint32_t                   cacheSize,
              std::shared_ptr<NativeAotCache> artifacts) -> std::shared_ptr<vm::Cache>
          { return std::make_shared<WasmCacheImpl>(cacheSize, std::move(artifacts)); },
          +[]() -> std::unique_ptr<vm::Memory> { return std::make_unique<ExecutionMemoryImpl>(); },
          +[](TransactionContext& transactionContext, const VMOptions& vmOptions,
              vm::Memory& memory, vm::Cache& cache,
              AccountNumber service) -> std::unique_ptr<vm::Context>
          {
             return std::make_unique<ExecutionContextImpl>(
                 transactionContext, vmOptions, static_cast<ExecutionMemoryImpl&>(memory),
                 static_cast<WasmCacheImpl&>(cache), service);
          }};
      return result;
   }
}  // namespace psibase::PSIBASE_VM_ENGINE_NS
