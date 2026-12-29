// ExecutionContext.hpp, implemented on top of whichever engines this build
// has. See VmEngine.hpp.

#include <psibase/VmEngine.hpp>

#include <psibase/BlockContext.hpp>
#include <psibase/NativeAotCache.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/db.hpp>
#include <psibase/headerValidation.hpp>
#include <psibase/serviceEntry.hpp>

#include <algorithm>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdlib>
#include <deque>
#include <list>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <thread>
#include <tuple>
#include <utility>

#include <unistd.h>

#if defined(__APPLE__)
#include <pthread.h>
#include <sys/qos.h>
#endif

// The build generates one PSIBASE_VM_ENGINE(namespace) line per engine.
namespace psibase
{
#define PSIBASE_VM_ENGINE(ns)     \
   namespace ns                   \
   {                              \
      const vm::Engine& engine(); \
   }
#include <psibase-vm-engines.inc>
#undef PSIBASE_VM_ENGINE
}  // namespace psibase

namespace psibase::vm
{
   namespace
   {
      const std::vector<const Engine*>& all()
      {
         static const std::vector<const Engine*> result{
#define PSIBASE_VM_ENGINE(ns) &ns::engine(),
#include <psibase-vm-engines.inc>
#undef PSIBASE_VM_ENGINE
         };
         return result;
      }

      const Engine* find(std::string_view name)
      {
         for (auto* engine : all())
            if (engine->name == name)
               return engine;
         return nullptr;
      }

      std::string known()
      {
         std::string result;
         for (auto* engine : all())
            result += (result.empty() ? "" : ", ") + std::string(engine->name);
         return result;
      }

      std::atomic<const Engine*>& choice()
      {
         static std::atomic<const Engine*> result{
             []
             {
                const char* name = std::getenv("PSIBASE_VM_ENGINE");
                if (!name || !*name)
                   return all().front();
                if (auto* engine = find(name))
                   return engine;
                throw std::runtime_error("PSIBASE_VM_ENGINE=" + std::string(name) +
                                         " is not an engine in this build (" + known() + ")");
             }()};
         return result;
      }

      std::atomic<bool>& debugging()
      {
         static std::atomic<bool> result{[]
                                         {
                                            const char* value =
                                                std::getenv("PSIBASE_DEBUG_SERVICES");
                                            return value && *value &&
                                                   std::string_view(value) != "0";
                                         }()};
         return result;
      }
   }  // namespace

   std::span<const Engine* const> engines()
   {
      return all();
   }

   const Engine& selected()
   {
      return *choice().load();
   }

   void select(std::string_view name)
   {
      auto* engine = find(name);
      if (!engine)
         throw std::runtime_error("no execution engine named " + std::string(name) +
                                  " in this build (" + known() + ")");
      choice().store(engine);
   }

   bool serviceDebugging()
   {
      return debugging().load();
   }

   void setServiceDebugging(bool enabled)
   {
      debugging().store(enabled);
   }
}  // namespace psibase::vm

namespace psibase
{
   // Only useful for genesis. `code` is the code as it is stored (one
   // Brotli stream) and `inflatedSize` what it inflates to; the caller has
   // held the two to the rule for stored code.
   void setCode(Database&          database,
                AccountNumber      service,
                uint8_t            vmType,
                uint8_t            vmVersion,
                std::uint32_t      inflatedSize,
                std::span<const char> code)
   {
      check(code.size(), "native setCode can't clear code");
      auto codeHash = sha256(code.data(), code.size());

      auto account = database.kvGet<CodeRow>(CodeRow::db, codeKey(service));
      check(account.has_value(), "setCode: unknown service account");
      check(account->codeHash == Checksum256{}, "native setCode can't replace code");
      account->codeHash  = codeHash;
      account->vmType    = vmType;
      account->vmVersion = vmVersion;
      database.kvPut(CodeRow::db, account->key(), *account);

      auto codeObj = database.kvGet<CodeByHashRow>(CodeByHashRow::db,
                                                   codeByHashKey(codeHash, vmType, vmVersion));
      if (!codeObj)
      {
         codeObj.emplace();
         codeObj->codeHash  = codeHash;
         codeObj->vmType    = vmType;
         codeObj->vmVersion    = vmVersion;
         codeObj->inflatedSize = inflatedSize;
         codeObj->code.assign(code.begin(), code.end());
      }
      database.kvPut(CodeByHashRow::db, codeObj->key(), *codeObj);
   }  // setCode

   // The node's rule for when code is compiled (WasmCache, ExecutionContext.hpp)
   // on top of what an engine provides. An engine with compile threads of its
   // own (LLVM AOT) is asked through vm::Cache; for one whose compileAhead
   // compiles before it returns (wasmtime) the compile threads are here.
   struct WasmCacheImpl
   {
      using Key   = std::tuple<Checksum256, VMOptions, std::uint8_t>;
      using Clock = std::chrono::steady_clock;
      // One compile, queued or running here. Everything but key and code is
      // read and written under `mutex`.
      struct Job
      {
         Key               key;
         std::vector<char> code;
         // The compile's own handle, if a speculative run started it and the
         // engine's compiler can be stopped (gofractally/psibase#2267).
         // Compiles a block needs have none: they run to completion.
         std::unique_ptr<vm::Cache::CompileCancel> cancel;
         // When the compile is abandoned: the node's bound, counted from the
         // moment the speculative run started it. None once something that
         // must have the module is waiting for it.
         std::optional<Clock::time_point> deadline;
         // The bound that deadline was set from.
         std::chrono::nanoseconds bound{0};
         // cancel() has been called. The compile thread is still in the
         // compiler until it notices.
         bool cancelRequested = false;
         // The compiler returned without a module because of that.
         bool abandoned = false;
         // A block, or anything else that compiles to completion, needs the
         // module: if the compile is abandoned it is run again, unbounded,
         // before the job ends.
         bool wanted = false;
         // The node is stopping: the runs waiting for the job stop waiting,
         // whatever becomes of the compile.
         bool released = false;
         // The compile thread is out of the compiler and the job is no
         // longer in flight.
         bool done = false;
      };
      // As the LLVM AOT adapter's own queue: beyond this, code waits for
      // its first execution.
      static constexpr std::size_t maxQueuedCompiles = 256;

      const vm::Engine*          engine;
      std::shared_ptr<vm::Cache> cache;

      std::mutex                       mutex;
      std::condition_variable          jobReady;
      std::condition_variable          compileDone;
      std::deque<std::shared_ptr<Job>> jobs;
      // Queued or running here. A job leaves when its compile thread has
      // returned from the compiler, not when its compile is given up: until
      // then it holds one of the places speculative runs may fill.
      std::map<Key, std::shared_ptr<Job>> inFlight;
      std::vector<std::thread>            workers;
      // Abandons the compiles whose deadline has passed. Started with the
      // first compile that has one.
      std::thread             deadlines;
      std::condition_variable deadlineChanged;
      bool                    stopping = false;
      // WasmCache::onCompilesFinished; called and replaced under its mutex.
      std::mutex               finishedMutex;
      std::function<void()>    finished;
      static std::chrono::nanoseconds fromEnvironment(const char*              name,
                                                      std::chrono::nanoseconds otherwise)
      {
         if (const char* value = std::getenv(name); value && *value)
         {
            char* end   = nullptr;
            auto  count = std::strtoull(value, &end, 10);
            if (end && !*end && count <= 24ull * 60 * 60 * 1000)
               return std::chrono::milliseconds(count);
         }
         return otherwise;
      }
      // The bound on a speculative run's compile. On an engine whose
      // compiler can be stopped this is a hard limit on what this node will
      // ever run speculatively: code that this machine does not compile
      // within it is abandoned at every attempt, never passes a speculative
      // run here, and so is never offered to a block this node produces
      // (WasmCache, ExecutionContext.hpp). It depends on the machine and its
      // load; the operator can raise it.
      std::atomic<std::chrono::nanoseconds::rep> speculativeWait{
          fromEnvironment("PSIBASE_SPECULATIVE_COMPILE_MS", std::chrono::seconds(5)).count()};
      // For how long code whose compile was abandoned at the bound is not
      // compiled again for a speculative run. 0: it always is.
      std::atomic<std::chrono::nanoseconds::rep> retryAfter{
          fromEnvironment("PSIBASE_SPECULATIVE_COMPILE_RETRY_MS", std::chrono::minutes(10))
              .count()};
      // The code whose compile was abandoned at the bound, so that the next
      // speculative run that needs it fails at once instead of occupying a
      // compile thread for the bound again. This is the node's memory of
      // what it just tried, not a verdict on the code, and unlike a refusal
      // (vm::Cache::refused) it never lets a transaction through or keeps
      // one out of a block: it is only in memory, and an entry goes when its
      // time is up, when the bound in effect is higher than the one it was
      // abandoned at, and when anything that compiles to completion asks for
      // the code. Least recently used first; under `mutex`.
      static constexpr std::size_t maxGivenUp = 4096;
      using GivenUp = WasmCache::CompileNotRetried;
      std::list<std::pair<Key, GivenUp>>                            givenUp;
      std::map<Key, std::list<std::pair<Key, GivenUp>>::iterator> givenUpIndex;
      std::atomic<std::uint64_t>                                    notRetried{0};
      // WasmCache::claims: the cache of the engines that count a claim's
      // gas, made at the first call. Under `claimsMutex`.
      std::mutex                     claimsMutex;
      std::shared_ptr<WasmCacheImpl> claims;

      WasmCacheImpl(const vm::Engine* engine, std::shared_ptr<vm::Cache> cache)
          : engine(engine), cache(std::move(cache))
      {
      }
      ~WasmCacheImpl()
      {
         {
            std::lock_guard lock{mutex};
            stopping = true;
            // What has not started is dropped: it is compiled when it is
            // first executed. Of what is running, a compile with a handle (a
            // speculative run's) is abandoned, so that the node's exit does
            // not wait for it; one without (a block's, or any compile of an
            // engine that cannot stop its compiler) finishes. That includes
            // a speculative run's compile a block came to need: with the
            // cache going, nothing is left that could use the module.
            for (const auto& job : jobs)
               inFlight.erase(job->key);
            jobs.clear();
            for (const auto& [key, job] : inFlight)
               if (job->cancel && !job->cancelRequested)
                  requestCancel(*job);
         }
         jobReady.notify_all();
         compileDone.notify_all();
         deadlineChanged.notify_all();
         for (auto& worker : workers)
            worker.join();
         if (deadlines.joinable())
            deadlines.join();
      }

      // With `mutex` held. The speculative runs waiting for the job stop
      // waiting now; the job stays in flight until its thread returns.
      void requestCancel(Job& job)
      {
         job.cancelRequested = true;
         job.deadline.reset();
         job.cancel->cancel();
         compileDone.notify_all();
      }

      // With `mutex` held: something that must have the module needs this
      // compile. It is no longer bounded, and if it has been abandoned
      // already it is run again before the job ends.
      void want(Job& job)
      {
         job.wanted = true;
         job.deadline.reset();
      }

      // With `mutex` held: the compile's bound has passed.
      void giveUp(Job& job)
      {
         if (const auto period = std::chrono::nanoseconds(retryAfter.load()); period.count() > 0)
         {
            forget(job.key);
            const auto now = std::chrono::system_clock::now();
            givenUp.emplace_back(
                job.key,
                GivenUp{job.bound, now,
                        now + std::chrono::duration_cast<std::chrono::system_clock::duration>(period),
                        Clock::now() + period});
            givenUpIndex[job.key] = std::prev(givenUp.end());
            if (givenUp.size() > maxGivenUp)
            {
               givenUpIndex.erase(givenUp.front().first);
               givenUp.pop_front();
            }
         }
         requestCancel(job);
      }

      // With `mutex` held.
      void forget(const Key& key)
      {
         if (auto it = givenUpIndex.find(key); it != givenUpIndex.end())
         {
            givenUp.erase(it->second);
            givenUpIndex.erase(it);
         }
      }

      // With `mutex` held: whether a speculative run under the bound `limit`
      // is not to compile this code now.
      std::optional<GivenUp> recall(const Key& key, std::chrono::nanoseconds limit)
      {
         auto it = givenUpIndex.find(key);
         if (it == givenUpIndex.end())
            return std::nullopt;
         const auto& entry = it->second->second;
         if (entry.expires <= Clock::now() || limit > entry.bound || retryAfter.load() <= 0)
         {
            forget(key);
            return std::nullopt;
         }
         givenUp.splice(givenUp.end(), givenUp, it->second);
         return entry;
      }

      // The node is stopping: no speculative run waits any longer, and the
      // compiles only they are waiting for are abandoned. One that a block
      // has come to need is left to finish: abandoning it would only have
      // it compiled again.
      void abandonSpeculative()
      {
         std::lock_guard lock{mutex};
         for (const auto& [key, job] : inFlight)
         {
            job->released = true;
            if (job->cancel && !job->cancelRequested && !job->wanted)
               requestCancel(*job);
         }
         compileDone.notify_all();
      }

      void watchDeadlines()
      {
         std::unique_lock lock{mutex};
         while (!stopping)
         {
            std::optional<Clock::time_point> next;
            const auto                       now = Clock::now();
            for (const auto& [key, job] : inFlight)
            {
               if (!job->deadline)
                  continue;
               if (*job->deadline <= now)
                  giveUp(*job);
               else if (!next || *job->deadline < *next)
                  next = job->deadline;
            }
            if (next)
               deadlineChanged.wait_until(lock, *next);
            else
               deadlineChanged.wait(lock);
         }
      }

      void runCompiles()
      {
#if defined(__APPLE__)
         // Runs are waiting on these threads; without a class they are
         // scheduled as background work on the efficiency cores.
         pthread_set_qos_class_self_np(QOS_CLASS_USER_INITIATED, 0);
#endif
         std::unique_lock lock{mutex};
         for (;;)
         {
            jobReady.wait(lock, [&] { return stopping || !jobs.empty(); });
            if (stopping)
               return;
            auto job = std::move(jobs.front());
            jobs.pop_front();
            for (;;)
            {
               // The handle outlives the compile it is given to: it is
               // released only below, once the compiler has returned.
               auto* cancel = job->cancel.get();
               lock.unlock();
               bool abandoned = false;
               try
               {
                  const auto& [hash, options, vmVersion] = job->key;
                  // Logs what it cannot compile and does not throw. A refusal
                  // is recorded by the engine (vm::Cache::refused) before
                  // this returns, so it is known by the time the key leaves
                  // inFlight. An abandoned compile is no refusal and leaves
                  // nothing behind.
                  if (cancel)
                     abandoned =
                         cache->compileCancellable(hash, job->code, options, vmVersion, *cancel) ==
                         vm::Cache::CompileEnd::abandoned;
                  else
                     cache->compileAhead(hash, job->code, options, vmVersion);
               }
               catch (...)
               {
               }
               lock.lock();
               job->abandoned = abandoned;
               if (!abandoned || !job->wanted || stopping)
                  break;
               // Abandoned, and since then a block has come to need the
               // module: compiled again here, without a handle. From here
               // on it is a block's compile like any other.
               job->cancel.reset();
               job->cancelRequested = false;
            }
            if (!job->abandoned)
               forget(job->key);
            job->done = true;
            inFlight.erase(job->key);
            compileDone.notify_all();
            if (inFlight.empty())
            {
               lock.unlock();
               {
                  std::lock_guard callback{finishedMutex};
                  if (finished)
                     finished();
               }
               lock.lock();
            }
         }
      }

      // Compiles queued or running, here or in the engine.
      std::size_t compilesInFlight()
      {
         if (cache->compilesInBackground())
            return cache->compilesInFlight();
         std::lock_guard lock{mutex};
         return inFlight.size();
      }

      bool compiling(const Key& key)
      {
         const auto& [hash, options, vmVersion] = key;
         if (cache->compilesInBackground())
            return !cache->awaitCompile(hash, options, vmVersion, std::chrono::nanoseconds(0));
         std::lock_guard lock{mutex};
         return inFlight.count(key) != 0;
      }

      // With `mutex` held.
      std::shared_ptr<Job> enqueue(const Key& key, std::span<const char> code)
      {
         auto job = std::make_shared<Job>(Job{key, {code.begin(), code.end()}});
         inFlight.emplace(key, job);
         jobs.push_back(job);
         if (workers.size() < WasmCache::maxSpeculativeCompiles && workers.size() < inFlight.size())
            workers.emplace_back([this] { runCompiles(); });
         jobReady.notify_one();
         return job;
      }

      // A compile for something that must have the module: never bounded.
      WasmCache::CompileStart start(const Key& key, std::span<const char> code)
      {
         const auto& [hash, options, vmVersion] = key;
         if (cache->compilesInBackground())
         {
            if (cache->contains(hash, options, vmVersion))
               return WasmCache::CompileStart::ready;
            if (compiling(key))
               return WasmCache::CompileStart::inFlight;
            cache->compileAhead(hash, code, options, vmVersion);
            return WasmCache::CompileStart::started;
         }
         std::lock_guard lock{mutex};
         // It is compiled to completion now, here or where it is first
         // executed: that it was abandoned at the bound is history.
         forget(key);
         if (cache->contains(hash, options, vmVersion))
            return WasmCache::CompileStart::ready;
         if (auto it = inFlight.find(key); it != inFlight.end())
         {
            want(*it->second);
            return WasmCache::CompileStart::inFlight;
         }
         // Not queued: it is compiled where it is first executed.
         if (stopping || jobs.size() >= maxQueuedCompiles)
            return WasmCache::CompileStart::inFlight;
         enqueue(key, code);
         return WasmCache::CompileStart::started;
      }

      // A speculative run's compile: started unless one is in flight or the
      // node has as many as it allows, and waited for under the node's bound.
      WasmCache::SpeculativeCompile speculative(const Key& key, std::span<const char> code)
      {
         using Start = WasmCache::CompileStart;
         using Wait  = WasmCache::CompileWait;
         const auto& [hash, options, vmVersion] = key;
         const auto limit = std::chrono::nanoseconds(speculativeWait.load());
         if (cache->compilesInBackground())
         {
            if (cache->contains(hash, options, vmVersion))
               return {Start::ready, Wait::finished};
            // The engine's own compile threads: nothing here can stop them.
            // The run stops waiting and the compile runs on.
            auto started = Start::inFlight;
            if (!compiling(key))
            {
               if (cache->compilesInFlight() >= WasmCache::maxSpeculativeCompiles)
                  return {Start::full, Wait::inFlight};
               cache->compileAhead(hash, code, options, vmVersion);
               started = Start::started;
            }
            const bool done = cache->awaitCompile(hash, options, vmVersion, limit);
            return {started, done ? Wait::finished : Wait::inFlight};
         }
         std::unique_lock lock{mutex};
         if (cache->contains(hash, options, vmVersion))
         {
            forget(key);
            return {Start::ready, Wait::finished};
         }
         // Abandoned at this bound a moment ago: not again so soon.
         if (auto given = recall(key, limit))
         {
            ++notRetried;
            return {Start::notRetried, Wait::abandoned, given};
         }
         std::shared_ptr<Job> job;
         auto                 started = Start::inFlight;
         if (auto it = inFlight.find(key); it != inFlight.end())
            job = it->second;
         else if (stopping || inFlight.size() >= WasmCache::maxSpeculativeCompiles)
            return {Start::full, Wait::inFlight};
         else
         {
            started     = Start::started;
            job         = enqueue(key, code);
            job->cancel = cache->makeCompileCancel();
            // The bound is the compile's: the runs that join it later do not
            // extend it, and none of them giving up ends it early.
            if (job->cancel)
            {
               job->bound    = limit;
               job->deadline = Clock::now() + limit;
               if (!deadlines.joinable())
                  deadlines = std::thread{[this] { watchDeadlines(); }};
               deadlineChanged.notify_all();
            }
         }
         // This run waits for its own bound, or until the compile is given
         // up; it does not wait for the compile thread to notice. A compile
         // that was given up and that a block has since come to need is a
         // block's compile: it is going to leave a module, and the run
         // waits for it as for any other compile in flight.
         auto gaveUp = [&] { return job->cancelRequested && !job->wanted; };
         compileDone.wait_for(lock, limit,
                              [&] { return job->done || job->released || gaveUp(); });
         // The run that started the compile stops waiting at the moment the
         // compile's bound passes, and may get here before the thread that
         // watches the bounds: the compile is given up either way.
         if (!job->done && job->deadline && *job->deadline <= Clock::now())
            giveUp(*job);
         if (job->done)
            return {started, job->abandoned ? Wait::abandoned : Wait::finished};
         return {started, gaveUp() ? Wait::abandoned : Wait::inFlight};
      }

      bool await(const Key& key, std::optional<std::chrono::nanoseconds> limit)
      {
         const auto& [hash, options, vmVersion] = key;
         if (cache->compilesInBackground())
            return cache->awaitCompile(hash, options, vmVersion, limit);
         std::unique_lock lock{mutex};
         auto             done = [&] { return inFlight.count(key) == 0; };
         if (!limit)
         {
            // The caller is going to have the module however long it takes.
            forget(key);
            if (auto it = inFlight.find(key); it != inFlight.end())
               want(*it->second);
            compileDone.wait(lock, done);
            return true;
         }
         return compileDone.wait_for(lock, *limit, done);
      }
   };

   WasmCache::WasmCache(uint32_t cacheSize, const std::filesystem::path& nativeArtifactPath)
       : WasmCache(cacheSize,
                   nativeArtifactPath.empty()
                       ? nullptr
                       : std::make_shared<NativeAotCache>(nativeArtifactPath))
   {
   }
   WasmCache::WasmCache(uint32_t cacheSize, std::shared_ptr<NativeAotCache> artifacts)
   {
      auto& engine = vm::selected();
      // Asked to debug, an engine that cannot must not quietly run without.
      if (vm::serviceDebugging() && !engine.serviceDebugging)
         throw std::runtime_error("execution engine " + std::string(engine.name) +
                                  " cannot debug services");
      impl = std::make_shared<WasmCacheImpl>(&engine,
                                             engine.makeCache(cacheSize, std::move(artifacts)));
   }
   WasmCache::WasmCache(const vm::Engine& engine, std::shared_ptr<vm::Cache> cache)
       : impl{std::make_shared<WasmCacheImpl>(&engine, std::move(cache))}
   {
   }
   WasmCache WasmCache::metered(uint32_t cacheSize, std::shared_ptr<NativeAotCache> artifacts)
   {
      auto& engine = vm::selected();
      if (!engine.makeMeteredCache)
         throw std::runtime_error("execution engine " + std::string(engine.name) +
                                  " cannot count gas");
      if (vm::serviceDebugging() && !engine.serviceDebugging)
         throw std::runtime_error("execution engine " + std::string(engine.name) +
                                  " cannot debug services");
      return WasmCache{engine, engine.makeMeteredCache(cacheSize, std::move(artifacts))};
   }
   bool WasmCache::isMetered() const
   {
      return impl->cache->isMetered();
   }
   WasmCache WasmCache::forClaims(uint32_t cacheSize, std::shared_ptr<NativeAotCache> artifacts)
   {
      auto& engine = vm::selected();
      if (!engine.makeClaimsCache)
         throw std::runtime_error("execution engine " + std::string(engine.name) +
                                  " cannot count a claim's gas");
      if (vm::serviceDebugging() && !engine.serviceDebugging)
         throw std::runtime_error("execution engine " + std::string(engine.name) +
                                  " cannot debug services");
      return WasmCache{engine, engine.makeClaimsCache(cacheSize, std::move(artifacts))};
   }
   bool WasmCache::isForClaims() const
   {
      return impl->cache->isForClaims();
   }
   WasmCache WasmCache::claims() const
   {
      if (isForClaims())
         return *this;
      std::lock_guard lock{impl->claimsMutex};
      if (!impl->claims)
         impl->claims = forClaims(claimModules, nullptr).impl;
      WasmCache result{*this};
      result.impl = impl->claims;
      return result;
   }
   WasmCache::WasmCache(const WasmCache& src) : impl{src.impl} {}
   WasmCache::WasmCache(WasmCache&& src) : impl{std::move(src.impl)} {}
   WasmCache::~WasmCache() {}

   std::vector<std::span<const char>> WasmCache::span() const
   {
      return impl->cache->span();
   }

   void WasmCache::compileAhead(const Checksum256&    hash,
                                std::span<const char> code,
                                const VMOptions&      options,
                                std::uint8_t          vmVersion)
   {
      impl->cache->compileAhead(hash, code, options, vmVersion);
      // Compiled to completion, by whatever must have the module.
      std::lock_guard lock{impl->mutex};
      impl->forget({hash, options, vmVersion});
   }

   void WasmCache::finishCompiles()
   {
      {
         std::unique_lock lock{impl->mutex};
         impl->compileDone.wait(lock, [&] { return impl->inFlight.empty(); });
      }
      impl->cache->finishCompiles();
   }

   bool WasmCache::contains(const Checksum256& hash,
                            const VMOptions&   options,
                            std::uint8_t       vmVersion) const
   {
      return impl->cache->contains(hash, options, vmVersion);
   }

   WasmCacheStats WasmCache::stats() const
   {
      auto result               = impl->cache->stats();
      result.compilesNotRetried = impl->notRetried.load();
      return result;
   }

   WasmCache::CompileStart WasmCache::compileInBackground(const Checksum256&    hash,
                                                          std::span<const char> code,
                                                          const VMOptions&      options,
                                                          std::uint8_t          vmVersion)
   {
      return impl->start({hash, options, vmVersion}, code);
   }

   WasmCache::SpeculativeCompile WasmCache::compileForSpeculativeRun(const Checksum256&    hash,
                                                                     std::span<const char> code,
                                                                     const VMOptions&      options,
                                                                     std::uint8_t vmVersion)
   {
      return impl->speculative({hash, options, vmVersion}, code);
   }

   bool WasmCache::awaitCompile(const Checksum256&                      hash,
                                const VMOptions&                        options,
                                std::uint8_t                            vmVersion,
                                std::optional<std::chrono::nanoseconds> limit)
   {
      return impl->await({hash, options, vmVersion}, limit);
   }

   bool WasmCache::mustDefer(const Checksum256&                            hash,
                             const std::function<std::span<const char>()>& code,
                             const VMOptions&                              options,
                             std::uint8_t                                  vmVersion)
   {
      // The common case: it is there. "There" is what the engine's
      // contains() says, and on wasmtime that is the memory cache only: a
      // module that is in the artifact store but not in memory is deferred
      // here for one block although loading it takes milliseconds. That is
      // deliberate for the write of a code row (the load is done by the
      // compile thread started below); do not read "compiled" as "in
      // memory or stored". At first use the wasmtime adapter looks in the
      // store itself before it asks, so a restarted producer defers nothing.
      if (impl->cache->contains(hash, options, vmVersion))
         return false;
      const WasmCacheImpl::Key key{hash, options, vmVersion};
      if (impl->compiling(key))
         return true;
      // The engine says a compile of this code ended without a module: its
      // compiler refuses it. Waiting for another compile would never end;
      // the transaction goes on, and the code fails where it is executed,
      // as on a node that never deferred. The same question on every
      // engine, whoever's threads compile; nothing is inferred here from
      // the module being absent.
      if (impl->cache->refused(hash, options, vmVersion))
         return false;
      // Anything else that is absent is not compiled yet (never compiled,
      // or compiled and evicted since): start a compile and defer. If it
      // arrived in the meantime there is nothing to wait for.
      return impl->start(key, code()) != CompileStart::ready;
   }

   std::chrono::nanoseconds WasmCache::speculativeCompileWait() const
   {
      return std::chrono::nanoseconds(impl->speculativeWait.load());
   }
   void WasmCache::setSpeculativeCompileWait(std::chrono::nanoseconds limit)
   {
      impl->speculativeWait.store(limit.count());
   }

   std::chrono::nanoseconds WasmCache::speculativeCompileRetry() const
   {
      return std::chrono::nanoseconds(impl->retryAfter.load());
   }
   void WasmCache::setSpeculativeCompileRetry(std::chrono::nanoseconds period)
   {
      impl->retryAfter.store(period.count());
   }

   void WasmCache::abandonSpeculativeCompiles()
   {
      impl->abandonSpeculative();
   }

   void WasmCache::onCompilesFinished(std::function<void()> callback)
   {
      std::lock_guard lock{impl->finishedMutex};
      impl->finished = std::move(callback);
   }

   void WasmCache::setCompileHook(std::function<void(const Checksum256&)> hook)
   {
      impl->cache->compileHook = std::move(hook);
   }

   const vm::Engine& vm::engineOf(const WasmCache& cache)
   {
      return *cache.impl->engine;
   }

   // A memory slot is created before anything says which engine will use it,
   // so each engine's part is made the first time that engine needs it.
   void vm::memoryReservationFailed(std::string_view what) noexcept
   {
      // Written without the allocator and without the logger: neither may
      // be usable when the address space has run out.
      static constexpr std::string_view head =
          "psibase: out of address space for a service's memory (";
      static constexpr std::string_view tail =
          "). Every limit this node accepts into chain state is one it must be able to "
          "honour, so this is the node's failure and not an outcome of what it was "
          "running: the process ends. Check the address space limit (ulimit -v) and the "
          "number of memory mappings the system allows.\n";
      for (auto text : {head, what.substr(0, 512), tail})
         if (::write(STDERR_FILENO, text.data(), text.size()) < 0)
            break;
      std::abort();
   }

   struct ExecutionMemoryImpl
   {
      struct Part
      {
         const vm::Engine*           owner;
         std::unique_ptr<vm::Memory> memory;
         // What the memory had reserved when the executing thread last
         // said (publish). Written under `mutex`, by that thread only.
         std::span<const char> shown;
      };
      // By the executing thread: read freely, changed under `mutex`. By
      // any other thread: read under `mutex`.
      std::vector<Part> parts;
      mutable std::mutex mutex;

      vm::Memory& get(const vm::Engine& engine)
      {
         for (auto& part : parts)
            if (part.owner == &engine)
               return *part.memory;
         std::unique_ptr<vm::Memory> memory;
         try
         {
            memory = engine.makeMemory();
         }
         catch (const std::exception& e)
         {
            vm::memoryReservationFailed(e.what());
         }
         catch (...)
         {
            vm::memoryReservationFailed("unknown failure");
         }
         memory->slot          = this;
         memory->onSpanChanged = [](void* self)
         { static_cast<ExecutionMemoryImpl*>(self)->publish(); };
         auto shown = memory->span();
         std::lock_guard lock{mutex};
         return *parts.emplace_back(&engine, std::move(memory), shown).memory;
      }

      // The executing thread: what other threads are shown is brought up
      // to date. The lock is taken only if a reservation changed.
      void publish()
      {
         for (auto& part : parts)
         {
            auto now = part.memory->span();
            if (now.data() != part.shown.data() || now.size() != part.shown.size())
            {
               std::lock_guard lock{mutex};
               part.shown = now;
            }
         }
      }
   };

   ExecutionMemory::ExecutionMemory()
   {
      impl = std::make_unique<ExecutionMemoryImpl>();
   }
   ExecutionMemory::ExecutionMemory(ExecutionMemory&& src)
   {
      impl = std::move(src.impl);
   }
   ExecutionMemory::~ExecutionMemory() {}

   void ExecutionMemory::appendSpans(std::vector<std::span<const char>>& out) const
   {
      std::lock_guard lock{impl->mutex};
      for (const auto& part : impl->parts)
         if (!part.shown.empty())
            out.push_back(part.shown);
   }

   ExecutionMemories::ExecutionMemories()
       : slots{std::make_unique<ExecutionMemory[]>(WasmConfigRow::executionMemorySlots)}
   {
   }
   ExecutionMemories::ExecutionMemories(ExecutionMemories&&) noexcept            = default;
   ExecutionMemories& ExecutionMemories::operator=(ExecutionMemories&&) noexcept = default;
   ExecutionMemories::~ExecutionMemories()                                       = default;
   std::size_t ExecutionMemories::size() const
   {
      return slots ? WasmConfigRow::executionMemorySlots : 0;
   }

   struct ExecutionContextImpl
   {
      std::unique_ptr<vm::Context> context;
   };

   std::optional<std::uint8_t> codeOfHash(Database& database, const Checksum256& codeHash)
   {
      // table 3, the hash, vmType 0: every version of this code that the
      // chain runs, the lowest first
      auto versions = psio::encode(psio::key{}, codeByHashKey(codeHash, 0, 0));
      versions.pop_back();
      auto found = database.kvGreaterEqualRaw(DbId::native, versions, versions.size());
      // (a key of this table is the matched bytes and the version's one)
      if (!found || found->key.size() != versions.size() + 1)
         return std::nullopt;
      return static_cast<std::uint8_t>(found->key[versions.size()]);
   }

   void checkClaimedCode(Database& database, const Checksum256& named)
   {
      check(named != Checksum256{}, Cause::code, claimNamesNoCode);
      check(codeOfHash(database, named).has_value(), Cause::code, claimCodeNotHeld);
   }

   CodeFound findCode(TransactionContext& transactionContext, const Named& named, bool called)
   {
      auto&       database = transactionContext.blockContext.db;
      const auto& dbMode   = transactionContext.dbMode;
      if (const auto* codeHash = std::get_if<Checksum256>(&named))
      {
         std::optional<std::uint8_t> storedVersion;
         if (dbMode.listed)
         {
            check(consensusChange::listed(transactionContext.listed, *codeHash) != nullptr,
                  Cause::refused, called ? listedCallsNotListed : claimCodeNotListed);
            storedVersion = codeOfHash(database, *codeHash);
            if (!storedVersion)
               throw EngineFailure{std::string{listedCodeNotInState}};
         }
         else
         {
            // (the code a claim names was looked for before this, with
            // the claim's text: what is not held here is code it calls)
            storedVersion = codeOfHash(database, *codeHash);
            check(storedVersion.has_value(), Cause::code, verifyCallsNotHeld);
         }
         return {CodeRow{.codeNum   = AccountNumber{},
                         .flags     = 0,
                         .codeHash  = *codeHash,
                         .vmType    = 0,
                         .vmVersion = 0},
                 DbId::native, *storedVersion};
      }
      const auto service = std::get<AccountNumber>(named);
      check(!dbMode.verifyOnly, Cause::node, byHashHasService0);
      if (dbMode.isSubjective)
      {
         // Check subjective first, then objective
         auto ca = database.kvGet<CodeRow>(DbId::nativeSubjective, codeKey(service));
         if (ca.has_value() && ca->codeHash != Checksum256{})
         {
            ca->flags &= CodeRow::localServiceFlags;
            ca->flags |= ExecutionContext::isLocal;
            const auto version = ca->vmVersion;
            return {std::move(*ca), DbId::nativeSubjective, version};
         }
      }
      // Use objective service
      auto ca = database.kvGet<CodeRow>(DbId::native, codeKey(service));
      check(ca.has_value(), Cause::code, "unknown service account: " + service.str());
      check(ca->codeHash != Checksum256{}, Cause::code, "service account has no code");
      ca->flags &= CodeRow::chainServiceFlags;
      const auto version = ca->vmVersion;
      return {std::move(*ca), DbId::native, version};
   }

   ExecutionContext::ExecutionContext(TransactionContext& transactionContext,
                                      const VMOptions&    vmOptions,
                                      ExecutionMemory&    memory,
                                      const Named&        named,
                                      bool                called)
   {
      // (kept for as long as the thread's own cache is: WasmCache::claims)
      const auto picked = transactionContext.codeCache();
      auto&      cache  = *picked.impl;
      impl          = std::make_unique<ExecutionContextImpl>();
      impl->context =
          cache.engine->makeContext(transactionContext, vmOptions, memory.impl->get(*cache.engine),
                                    *cache.cache, named, called);
      // (An engine that replaces a reservation later says so itself:
      // vm::Memory::spanChanged.)
      memory.impl->publish();
      impl->context->rebind(this);
   }

   ExecutionContext::ExecutionContext(ExecutionContext&& src)
   {
      impl = std::move(src.impl);
      impl->context->rebind(this);
   }
   ExecutionContext::~ExecutionContext() {}

   void ExecutionContext::registerHostFunctions()
   {
      for (auto* engine : vm::engines())
         engine->registerHostFunctions();
   }

   std::uint32_t ExecutionContext::remainingStack() const
   {
      return impl->context->remainingStack();
   }
   void ExecutionContext::execProcessTransaction(ActionContext& actionContext)
   {
      impl->context->execProcessTransaction(actionContext);
   }
   void ExecutionContext::execCalled(uint64_t callerFlags, ActionContext& actionContext)
   {
      impl->context->execCalled(callerFlags, actionContext);
   }
   void ExecutionContext::execServe(ActionContext& actionContext)
   {
      impl->context->execServe(actionContext);
   }
   void ExecutionContext::exec(ActionContext& actionContext, std::string_view fn)
   {
      impl->context->exec(actionContext, fn);
   }
   void ExecutionContext::asyncTimeout()
   {
      impl->context->asyncTimeout();
   }
}  // namespace psibase
