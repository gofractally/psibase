// The wasmtime execution engine (see VmEngine.hpp).
//
// wasmtime (Cranelift) executes; psizam decides what may execute. Every
// service still passes validateNativeWasm and psizam's parser under
// NativeVMOptions, so limits and enabled proposals are the chain policy. That
// parse also yields psizam's per-function stack costs, which wasmtime's
// compiler enforces so the stack-overflow point is the same as on psizam's
// engines. The module itself is compiled as deployed: nothing rewrites it.
//
// ExecutionContext.cpp is the psizam counterpart of this file.

#include <psibase/NativeFunctions.hpp>

#include <atomic>
#include <cstdio>
#include <initializer_list>
#include <list>
#include <map>
#include <mutex>
#include <optional>
#include <psibase/ActionContext.hpp>
#include <psibase/NativeAotCache.hpp>
#include <psibase/NativeHostFunctions.hpp>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/VmEngine.hpp>
#include <psibase/WasmtimeHost.hpp>
#include <psibase/claimDraws.hpp>
#include <psibase/crypto.hpp>
#include <psibase/db.hpp>
#include <psibase/finally.hpp>
#include <psibase/log.hpp>
#include <psizam/wasmtime_admission.hpp>
#include <psizam/wasmtime_backend.hpp>
#include <stdexcept>
#include <tuple>

namespace wt = psizam::wasmtime;

namespace psibase::vm_wasmtime
{
   struct ExecutionContextImpl;

   namespace
   {
      // Native stack for wasm, per executing thread. The byte budget
      // (max_stack_bytes) must run out long before this does: a frame was
      // measured at up to 1.72 native bytes per budget byte (psizam's
      // "byte budget ends recursion before the native stack can" test), and
      // each nested service call adds host frames on top.
      constexpr std::uint64_t nativeStackBytes     = serviceNativeStackBytes;
      constexpr std::uint64_t nativeBytesPerBudget = 16;
      // The setting of a set of limits is held to these two where a code
      // is loaded and before any claim of a transaction is looked at, by
      // one function that every engine's build has (checkStackSetting,
      // PsizamPolicy.hpp): its two numbers are these.
      static_assert(nativeStackBytes == entryNativeStackBytes);
      static_assert(nativeBytesPerBudget == entryNativeBytesPerBudget);

      // Instance slots kept by each pooled engine. A transfer runs about
      // sixteen services, each a new instance, and a slot stays warm for the
      // service that last used it. Zero turns the pool off; anything the pool
      // cannot serve runs on the engine without one.
      std::uint32_t pooledInstances()
      {
         static const std::uint32_t count = []() -> std::uint32_t
         {
            if (const char* text = std::getenv("PSIBASE_WASMTIME_POOL"))
               return static_cast<std::uint32_t>(std::strtoul(text, nullptr, 10));
            return 256;
         }();
         return count;
      }

      // The slots of a pooled engine that counts gas: an index thread has
      // one instance of each service it has events for in the block, and
      // the verify code a transaction's claims name is a handful.
      std::uint32_t meteredPooledInstances()
      {
         return std::min<std::uint32_t>(pooledInstances(), 64);
      }

      // The innermost frames kept of a failed call's stack. A stack overflow is
      // thousands of frames deep and every one kept is looked up and logged.
      constexpr std::uint32_t backtraceFrames = 128;

      // `debug` is vm::serviceDebugging() as the WasmCache found it. It only
      // adds what a developer can observe from outside the chain: the code it
      // compiles differs, what that code computes does not.
      //
      // `counts`: what the engine's code counts as it runs (Counts). An
      // engine that counts gas counts the operators it runs (wasmtime's
      // fuel) and an instance stops when the gas it was given is used up.
      // That is other code than an engine without makes of the same module:
      // what counts gas has engines of its own, and what counts a claim's
      // gas has its own again.
      wt::engine_options engineOptions(psizam::float_profile profile,
                                       bool                  debug,
                                       bool                  pooled = false,
                                       Counts                counts = Counts::nothing)
      {
         wt::engine_options o;
         // Mirrors NativeVMOptions; psizam's validator has the final word.
         o.features           = wasmFeatures;
         o.fp                 = profile == psizam::float_profile::strict
                                    ? wt::float_profile::strict
                                    : wt::float_profile::performance;
         o.native_stack       = nativeStackBytes;
         o.epoch_interruption = true;
         if (debug)
         {
            o.backtrace            = true;
            o.backtrace_details    = true;
            o.backtrace_max_frames = backtraceFrames;
            o.debug_info           = true;
         }
         o.fuel = counts != Counts::nothing;
         // THE TABLE IS GIVEN WHERE A CLAIM'S GAS IS COUNTED AND NOWHERE
         // ELSE (doc/consensus/claims-build.md, 4.1). Every other engine is
         // told no table: an index thread's counts by the engine's own, as
         // it did, and the code and the key of every other are what they
         // were.
         if (counts == Counts::claimGas)
            o.operator_costs = claimOperatorCosts();
         if (pooled)
         {
            o.pool_instances =
                counts != Counts::nothing ? meteredPooledInstances() : pooledInstances();
            o.pool_table_elements = 65536;
         }
         return o;
      }

      // One wasmtime engine per float profile: the profile a service runs
      // under comes from the version its code was deployed with.
      // Modules are compiled and instantiated here: instances come from the
      // engine's pool of slots.
      wt::runtime<ExecutionContextImpl> pooledRuntime(psizam::float_profile profile,
                                                      bool                  debug,
                                                      Counts                counts)
      {
         try
         {
            return wt::runtime<ExecutionContextImpl>{engineOptions(profile, debug, true, counts)};
         }
         catch (const wt::error&)
         {
            // The pool reserves address space for every slot up front. Where
            // the system refuses that, instances are created one at a time.
            return wt::runtime<ExecutionContextImpl>{engineOptions(profile, debug, false, counts)};
         }
      }

      // The engines of one debugging mode. Debugging is a property of an
      // engine, so services being debugged run on engines of their own. So is
      // counting gas: what runs under a gas limit has its own as well, and
      // so is the table the gas is counted by: a claim's run has its own.
      struct Runtimes
      {
         wt::runtime<ExecutionContextImpl> pooledStrict;
         wt::runtime<ExecutionContextImpl> pooledPerformance;
         // The same engines without a pool, for an instance the pool cannot
         // provide. They run the same compiled code.
         wt::runtime<ExecutionContextImpl> unpooledStrict;
         wt::runtime<ExecutionContextImpl> unpooledPerformance;

         // The whole table these engines count by, where they were given
         // one (Counts::claimGas): what the engine itself says it has, the
         // node's entries among the engine's own. It is part of the key of
         // the code they compile (artifactKeyOf).
         std::optional<wt::operator_cost_table> costs;

         // Links the host functions into every engine.
         Runtimes(bool debug, Counts counts);

         wt::runtime<ExecutionContextImpl>& pooled(psizam::float_profile profile)
         {
            return profile == psizam::float_profile::strict ? pooledStrict : pooledPerformance;
         }
         wt::runtime<ExecutionContextImpl>& unpooled(psizam::float_profile profile)
         {
            return profile == psizam::float_profile::strict ? unpooledStrict : unpooledPerformance;
         }
      };

      // Made at first use, so a node that never debugs has no debugging
      // engines, and one that counts no gas has none that count it.
      Runtimes& runtimes(bool debug, Counts counts = Counts::nothing);

      psizam::float_profile profileOf(wt::float_profile profile)
      {
         return profile == wt::float_profile::strict ? psizam::float_profile::strict
                                                     : psizam::float_profile::performance;
      }

      // THE WEIGHTS OF A CLAIM'S RUN: what one execution of an operator
      // counts where it is more than 1 (the Rust node's `claim_weights`,
      // rust/node/psizam/src/engine/config.rs, which says what each number
      // was measured from). An entry of the engine's table is one byte.
      namespace claimWeights
      {
         // A load and a store of any width and kind.
         constexpr std::uint8_t load  = 16;
         constexpr std::uint8_t store = 16;
         // An integer div or rem, and an integer popcnt.
         constexpr std::uint8_t divide = 4;
         constexpr std::uint8_t popcnt = 4;
         // A call: by its number, through a table, through a reference;
         // and each as a tail call.
         constexpr std::uint8_t call         = 64;
         constexpr std::uint8_t callIndirect = 64;
         constexpr std::uint8_t if_          = 8;
         constexpr std::uint8_t brIf         = 4;
         constexpr std::uint8_t brTable      = 8;
         // The operator; its bytes or elements count 1 each besides.
         constexpr std::uint8_t memoryCopy = 32;
         constexpr std::uint8_t memoryInit = 8;
         constexpr std::uint8_t tableCopy  = 4;
         constexpr std::uint8_t tableInit  = 4;
         constexpr std::uint8_t memoryFill = 128;
         constexpr std::uint8_t elemDrop   = 8;
         // A grow, granted or refused; nothing by its size.
         constexpr std::uint8_t tableGrow  = 16;
         constexpr std::uint8_t memoryGrow = 32;
      }  // namespace claimWeights
   }  // namespace

   wt::engine_options serviceEngineOptions(wt::float_profile profile,
                                           bool              debug,
                                           bool              pooled,
                                           bool              metered)
   {
      return engineOptions(profileOf(profile), debug, pooled,
                           metered ? Counts::indexGas : Counts::nothing);
   }

   wt::engine_options claimEngineOptions(wt::float_profile profile, bool debug, bool pooled)
   {
      return engineOptions(profileOf(profile), debug, pooled, Counts::claimGas);
   }

   const std::vector<wt::operator_cost>& claimOperatorCosts()
   {
      static const std::vector<wt::operator_cost> table = []
      {
         using namespace claimWeights;
         std::vector<wt::operator_cost> entries;
         auto weigh = [&](std::uint8_t cost, std::initializer_list<const char*> names)
         {
            for (const char* name : names)
               entries.push_back({name, cost});
         };
         // The six operators the engine's own table counts nothing for
         // and a claim's run counts: every operator the code executes
         // counts. (Else and End stay at nothing: they are no instructions
         // of their own, they mark where a block, a loop, an if or a
         // function body ends.)
         weigh(1, {"Nop", "Drop", "Block", "Loop", "Return", "Unreachable"});
         // Every load the engine names, at one weight: of an integer, a
         // float or a vector, atomic or not; and every store. (The code a
         // claim names is to hold no float, no vector and no atomic
         // operator, doc/consensus/claims.md, section 7. They are loads
         // and stores all the same, and no entry is left to be thought of
         // if that rule is ever changed.)
         weigh(load, {"I32Load",          "I64Load",          "F32Load",         "F64Load",
                      "I32Load8S",        "I32Load8U",        "I32Load16S",      "I32Load16U",
                      "I64Load8S",        "I64Load8U",        "I64Load16S",      "I64Load16U",
                      "I64Load32S",       "I64Load32U",       "I32AtomicLoad",   "I64AtomicLoad",
                      "I32AtomicLoad8U",  "I32AtomicLoad16U", "I64AtomicLoad8U", "I64AtomicLoad16U",
                      "I64AtomicLoad32U", "V128Load",         "V128Load8x8S",    "V128Load8x8U",
                      "V128Load16x4S",    "V128Load16x4U",    "V128Load32x2S",   "V128Load32x2U",
                      "V128Load8Splat",   "V128Load16Splat",  "V128Load32Splat", "V128Load64Splat",
                      "V128Load32Zero",   "V128Load64Zero",   "V128Load8Lane",   "V128Load16Lane",
                      "V128Load32Lane",   "V128Load64Lane"});
         weigh(store,
               {"I32Store",         "I64Store",        "F32Store",         "F64Store",
                "I32Store8",        "I32Store16",      "I64Store8",        "I64Store16",
                "I64Store32",       "I32AtomicStore",  "I64AtomicStore",   "I32AtomicStore8",
                "I32AtomicStore16", "I64AtomicStore8", "I64AtomicStore16", "I64AtomicStore32",
                "V128Store",        "V128Store8Lane",  "V128Store16Lane",  "V128Store32Lane",
                "V128Store64Lane"});
         weigh(divide, {"I32DivS", "I32DivU", "I32RemS", "I32RemU", "I64DivS", "I64DivU", "I64RemS",
                        "I64RemU"});
         weigh(popcnt, {"I32Popcnt", "I64Popcnt"});
         weigh(call, {"Call", "ReturnCall"});
         weigh(callIndirect, {"CallIndirect", "ReturnCallIndirect", "CallRef", "ReturnCallRef"});
         weigh(if_, {"If"});
         weigh(brIf, {"BrIf"});
         weigh(brTable, {"BrTable"});
         weigh(memoryCopy, {"MemoryCopy"});
         weigh(memoryInit, {"MemoryInit"});
         weigh(tableCopy, {"TableCopy"});
         weigh(tableInit, {"TableInit"});
         weigh(elemDrop, {"ElemDrop"});
         weigh(tableGrow, {"TableGrow"});
         weigh(memoryGrow, {"MemoryGrow"});
         weigh(memoryFill, {"MemoryFill"});
         // A GROW COSTS NOTHING BY ITS SIZE IN THIS TABLE, whatever is
         // asked and whatever is granted: its operator's weight alone. A
         // page a memory.grow is granted is paid besides, to the node and
         // not by this table (doc/consensus/claims-build.md, 4.1,
         // "Memory"). With a unit for each page or element here the count
         // would hang on the engine's compiler, which counts them after
         // the grow except where it sees their number as a constant.
         weigh(0, {"memory_grow_per_page", "table_grow_per_element"});
         return entries;
      }();
      return table;
   }

   Checksum256 costTableDigest(const wt::operator_cost_table& table)
   {
      auto entries = [](const std::vector<wt::operator_cost>& list)
      {
         std::vector<std::tuple<std::string, std::uint8_t>> result;
         result.reserve(list.size());
         for (const auto& entry : list)
            result.emplace_back(entry.name, entry.cost);
         return result;
      };
      return sha256(std::tuple{entries(table.operators), entries(table.by_size)});
   }

   NativeAotCache::Key artifactKeyOf(const Checksum256&             hash,
                                     const VMOptions&               vmOptions,
                                     std::uint8_t                   vmVersion,
                                     const wt::engine_options&      options,
                                     const wt::operator_cost_table* costs)
   {
      // An engine that was given entries counts by a table of its own, and
      // the key of its code holds that table; no other key does.
      if ((costs != nullptr) != !options.operator_costs.empty())
         throw std::logic_error(
             "the key of kept code holds a table of costs where the engine "
             "was given one, and there alone");
      auto fields = std::tuple{std::string("psibase-wasmtime-artifact-v5"), hash, vmOptions,
                               vmVersion, options.features, std::uint32_t(options.fp),
                               // Service debugging: the two debugging options an artifact is
                               // tied to. A runtime only loads artifacts made with the same.
                               options.backtrace_details, options.debug_info,
                               std::string(wt::build_identity())};
      // Code that counts gas is other code, and a runtime only loads what
      // counts as it does. Only its key has the field: the key of every
      // other module is the bytes it always was. And only the key of code
      // that counts by a table of the node's has the two fields after it:
      // the key of an index thread's module is the bytes it was too.
      //
      // (The code these engines compile is not yet held to the rule of the
      // code a claim names, no float, no vector and no atomic operator.
      // What builds that rule moves this key, or code kept before the rule
      // would be found after it: doc/consensus/claims-build.md, 4.9.)
      const auto digest = !options.fuel ? sha256(fields)
                          : !costs
                              ? sha256(std::tuple_cat(fields, std::tuple{std::string("fuel")}))
                              : sha256(std::tuple_cat(fields, std::tuple{std::string("fuel"),
                                                                         std::string("cost table"),
                                                                         costTableDigest(*costs)}));
      NativeAotCache::Key key;
      std::copy(digest.begin(), digest.end(), key.begin());
      return key;
   }

   // Compiled modules, most recently used last. A wasmtime module is shared:
   // any number of transactions run instances of it at once, so entries are
   // copied out rather than checked out.
   struct WasmCacheImpl : vm::Cache
   {
      // Code under different versions compiles differently from the same bytes.
      using Key = std::tuple<Checksum256, VMOptions, std::uint8_t>;
      struct Entry
      {
         Key        key;
         // The compiled module. It carries where its entry points are: the
         // engine finds them, and checks their signatures, when a module is
         // compiled or loaded.
         wt::module module;
         // Set if the module belongs to the engine without an instance pool
         // because it does not fit a pool slot at all (see Compiled).
         bool       poolless = false;
         // The module loaded into the engine without an instance pool, once
         // an instance of it could not be taken from the pool.
         std::optional<wt::module> unpooled;
      };
      // A compiled module and the engine it belongs to. wasmtime checks a
      // module against the instance pool's slot size when the pooled engine
      // compiles or loads it, so a module that is too large for a slot (its
      // table, or the instance itself) cannot exist there. Such a module is
      // compiled on the engine without a pool and always instantiated there:
      // the pool's slot size is this node's tuning and never decides whether
      // a service can run (gofractally/psibase#2272).
      struct Compiled
      {
         wt::module module;
         bool       poolless = false;
      };
      static bool exceedsPool(const std::exception& e)
      {
         return std::string_view(e.what()).find("pooling allocator") != std::string_view::npos;
      }
      mutable std::mutex                           mutex;
      std::uint32_t                                cacheSize;
      std::list<Entry>                             entries;
      std::map<Key, std::list<Entry>::iterator>    index;
      // Code compileAhead could not compile (vm::Cache::refused): recorded
      // there, removed where a module of it is added.
      vm::RefusedCode<Key>                         refusedCode;
      // Compiled modules kept between runs. wasmtime executes what it loads
      // from here as it is; the cache returns only what it has verified
      // (NativeAotCache.hpp).
      std::shared_ptr<NativeAotCache>              artifacts;
      std::atomic<std::uint64_t>                   compiled{0};
      std::atomic<std::uint64_t>                   loaded{0};
      // Of those, the modules that went to the engine without a pool.
      std::atomic<std::uint64_t>                   compiledPoolless{0};
      std::atomic<std::uint64_t>                   loadedPoolless{0};
      // Compiles given up through their handle (compileCancellable).
      std::atomic<std::uint64_t>                   compilesAbandoned{0};
      // Whether the services of this cache run with debugging support. Fixed
      // for the cache's lifetime: its modules belong to that mode's engines.
      const bool                                   debug = vm::serviceDebugging();
      // What the modules of this cache count (WasmCache::metered,
      // WasmCache::forClaims). Fixed for the cache's lifetime, as `debug`
      // is and for the same reason: such a module is of an engine that
      // counts so.
      const Counts counts;

      WasmCacheImpl(std::uint32_t                   cacheSize,
                    std::shared_ptr<NativeAotCache> store,
                    Counts                          counts = Counts::nothing)
          : cacheSize{cacheSize},
            // (A cache of the claim engines keeps compiled code between
            // runs only in a store it was handed: the store a node
            // configures is the other caches'. WasmCache::claims hands
            // none.)
            artifacts(store                        ? std::move(store)
                      : counts == Counts::claimGas ? nullptr
                                                   : nativeAotCacheFromEnvironment()),
            counts{counts}
      {
         // An engine that cannot be made is known here, not at the first
         // module. (The engines that count no gas are made as the node
         // starts: registerHostFunctions.)
         if (counts != Counts::nothing)
            engines();
      }

      // The engines the modules of this cache belong to.
      Runtimes& engines() const { return runtimes(debug, counts); }

      bool isMetered() const override { return counts == Counts::indexGas; }
      bool isForClaims() const override { return counts == Counts::claimGas; }

      // Everything that determines the compiled code (artifactKeyOf): the
      // table of costs too, where these engines count by one.
      NativeAotCache::Key artifactKey(const Checksum256&    hash,
                                      const VMOptions&      vmOptions,
                                      std::uint8_t          vmVersion,
                                      psizam::float_profile profile) const
      {
         const auto& table = engines().costs;
         return artifactKeyOf(hash, vmOptions, vmVersion,
                              engineOptions(profile, debug, false, counts),
                              table ? &*table : nullptr);
      }

      // The module for stored code that is not in memory: from the artifact
      // store, or compiled now and stored. `code()` is called, for the wasm,
      // only if it has to be compiled. Throws the admission error, or the
      // compiler's.
      //
      // Called on the thread that needs the module, with no lock held: two
      // threads that need the same new module both compile it and store the
      // same artifact, and different modules compile side by side.
      //
      // With a `cancel`, a compile from wasm that is abandoned through it
      // throws wt::compile_cancelled: nothing was compiled, counted or
      // stored.
      template <typename Code>
      Compiled obtain(const Checksum256&        hash,
                      const VMOptions&          vmOptions,
                      std::uint8_t              vmVersion,
                      psizam::float_profile     profile,
                      Code&&                    code,
                      const wt::compile_cancel* cancel = nullptr)
      {
         // An artifact stored under this key was admitted and compiled from
         // this exact service under these exact limits by this build, and
         // the store returns it only if it is what was stored.
         const auto key = artifactKey(hash, vmOptions, vmVersion, profile);
         if (artifacts)
            if (auto stored = artifacts->load(key))
               try
               {
                  const std::span artifact(reinterpret_cast<const std::uint8_t*>(stored->data()),
                                           stored->size());
                  Compiled        module = [&]
                  {
                     try
                     {
                        return Compiled{engines().pooled(profile).load(artifact)};
                     }
                     catch (const std::exception& e)
                     {
                        if (!exceedsPool(e))
                           throw;
                        return Compiled{engines().unpooled(profile).load(artifact), true};
                     }
                  }();
                  ++loaded;
                  if (module.poolless)
                     ++loadedPoolless;
                  PSIBASE_LOG(loggers::generic::get(), debug)
                      << "Service code " << loggers::to_string(hash) << " (vmVersion "
                      << unsigned(vmVersion) << ") loaded from the compiled-module cache";
                  return module;
               }
               catch (const std::exception&)
               {
                  // Intact, but this engine will not take it: compile again.
               }
         // Admission is psizam's: the same checks, in the same order, as
         // the psizam engines apply before they compile.
         const std::span<const std::uint8_t> wasm     = code();
         // `code` may have waited for a compile of this module on another
         // thread (TransactionContext::codeNotCompiled).
         if (auto ready = get(hash, vmOptions, vmVersion))
            return *ready;
         if (compileHook)
            compileHook(hash);
         const auto                          admitted =
             // Chain code reached here through the chain's own rule
             // (TransactionContext::admitCode); what this must also let
             // through is the code of node-local services.
             refusalIsCode(
                 [&] { return admitNativeWasm(wasm, vmOptions, vmVersion, AdmissionScope::local); });
         Compiled result = [&]
         {
            try
            {
               return Compiled{
                   engines().pooled(profile).compile_metered(wasm, admitted.costs, cancel)};
            }
            catch (const wt::compile_cancelled&)
            {
               throw;
            }
            catch (const std::exception& e)
            {
               if (!exceedsPool(e))
                  throw;
               return Compiled{
                   engines().unpooled(profile).compile_metered(wasm, admitted.costs, cancel), true};
            }
         }();
         auto& module = result.module;
         ++compiled;
         if (result.poolless)
            ++compiledPoolless;
         std::size_t stored = 0;
         if (artifacts)
         {
            auto artifact = module.serialize();
            stored        = artifact.size();
            artifacts->store(
                key, std::span(reinterpret_cast<const char*>(artifact.data()), artifact.size()));
         }
         PSIBASE_LOG(loggers::generic::get(), debug)
             << "Service code " << loggers::to_string(hash) << " (vmVersion " << unsigned(vmVersion)
             << ") compiled: " << wasm.size() << " bytes of wasm, " << stored
             << " bytes of native code";
         return result;
      }

      std::optional<Compiled> get(const Checksum256& hash,
                                  const VMOptions&   vmOptions,
                                  std::uint8_t       vmVersion)
      {
         std::lock_guard lock{mutex};
         auto            it = index.find(Key{hash, vmOptions, vmVersion});
         if (it == index.end())
            return std::nullopt;
         entries.splice(entries.end(), entries, it->second);
         return Compiled{it->second->module, it->second->poolless};
      }

      // The module as the engine without an instance pool holds it.
      wt::module unpooled(const Checksum256&    hash,
                          const VMOptions&      vmOptions,
                          std::uint8_t          vmVersion,
                          psizam::float_profile profile,
                          const wt::module&     module)
      {
         const Key key{hash, vmOptions, vmVersion};
         {
            std::lock_guard lock{mutex};
            auto            it = index.find(key);
            if (it != index.end() && it->second->unpooled)
               return *it->second->unpooled;
         }
         const auto artifact = module.serialize();
         auto            loaded   = engines().unpooled(profile).load(artifact);
         std::lock_guard lock{mutex};
         auto            it = index.find(key);
         if (it != index.end() && !it->second->unpooled)
            it->second->unpooled = loaded;
         return loaded;
      }

      // wasmtime owns its code and memory mappings.
      std::vector<std::span<const char>> span() const override { return {}; }

      // Cranelift compiles a service in tens of milliseconds, so there is no
      // queue and no second tier: the code is compiled here, on the thread
      // that stored it, and is in memory and in the artifact store when this
      // returns. The caller has admitted it (TransactionContext::admitCode).
      // If the compiler still refuses it, that is this node's fault, not the
      // transaction's: it is logged, the code stays stored, and whatever
      // executes it first tries again and reports the error.
      void compileAhead(const Checksum256&    hash,
                        std::span<const char> code,
                        const VMOptions&      vmOptions,
                        std::uint8_t          vmVersion) override
      {
         compile(hash, code, vmOptions, vmVersion, nullptr);
      }

      // Cranelift can be stopped: between the functions of a module, between
      // the passes over a function and inside register allocation. What it
      // does not interrupt is short (psizam's wasmtime/README.md).
      struct Cancel : CompileCancel
      {
         wt::compile_cancel handle;
         void               cancel() override { handle.cancel(); }
      };
      std::unique_ptr<CompileCancel> makeCompileCancel() const override
      {
         return std::make_unique<Cancel>();
      }
      CompileEnd compileCancellable(const Checksum256&    hash,
                                    std::span<const char> code,
                                    const VMOptions&      vmOptions,
                                    std::uint8_t          vmVersion,
                                    CompileCancel&        cancel) override
      {
         return compile(hash, code, vmOptions, vmVersion, &static_cast<Cancel&>(cancel).handle);
      }

      CompileEnd compile(const Checksum256&        hash,
                         std::span<const char>     code,
                         const VMOptions&          vmOptions,
                         std::uint8_t              vmVersion,
                         const wt::compile_cancel* cancel)
      {
         try
         {
            auto profile = nativeFloatProfile(vmVersion);
            if (!profile)
            {
               // Nothing here compiles it, now or later.
               std::lock_guard lock{mutex};
               refusedCode.record(Key{hash, vmOptions, vmVersion});
               return CompileEnd::finished;
            }
            if (contains(hash, vmOptions, vmVersion))
               return CompileEnd::finished;
            add(hash, vmOptions, vmVersion,
                obtain(
                    hash, vmOptions, vmVersion, *profile,
                    [&]
                    {
                       return std::span(reinterpret_cast<const std::uint8_t*>(code.data()),
                                        code.size());
                    },
                    cancel));
         }
         catch (const wt::compile_cancelled&)
         {
            // Not a refusal and not a failure: the node stopped waiting.
            // Nothing is recorded, so the code is compiled again when it is
            // next asked for.
            ++compilesAbandoned;
            PSIBASE_LOG(loggers::generic::get(), info)
                << "Service code " << loggers::to_string(hash) << " (vmVersion "
                << unsigned(vmVersion) << "): the compile was abandoned";
            return CompileEnd::abandoned;
         }
         catch (const std::exception& e)
         {
            PSIBASE_LOG(loggers::generic::get(), error)
                << "Service code " << loggers::to_string(hash) << " (vmVersion "
                << unsigned(vmVersion) << ") was not compiled when it was stored: " << e.what()
                << ". It stays stored and is compiled again when it is first executed.";
            // The explicit record a producer's deferral asks for: without
            // it the code would be deferred until its transaction expired.
            std::lock_guard lock{mutex};
            refusedCode.record(Key{hash, vmOptions, vmVersion});
         }
         return CompileEnd::finished;
      }

      bool refused(const Checksum256& hash,
                   const VMOptions&   vmOptions,
                   std::uint8_t       vmVersion) const override
      {
         std::lock_guard lock{mutex};
         return refusedCode.contains(Key{hash, vmOptions, vmVersion});
      }

      bool contains(const Checksum256& hash,
                    const VMOptions&   vmOptions,
                    std::uint8_t       vmVersion) const override
      {
         std::lock_guard lock{mutex};
         return index.count(Key{hash, vmOptions, vmVersion}) != 0;
      }

      WasmCacheStats stats() const override
      {
         return {compiled.load(), loaded.load(), artifacts ? artifacts->discarded() : 0,
                 compiledPoolless.load(), loadedPoolless.load(), compilesAbandoned.load()};
      }

      void add(const Checksum256& hash,
               const VMOptions&   vmOptions,
               std::uint8_t       vmVersion,
               const Compiled&    compiled)
      {
         std::lock_guard lock{mutex};
         Key             key{hash, vmOptions, vmVersion};
         refusedCode.erase(key);
         if (index.count(key))
            return;
         entries.push_back(Entry{key, compiled.module, compiled.poolless});
         index[key] = std::prev(entries.end());
         while (entries.size() > cacheSize)
         {
            index.erase(entries.front().key);
            entries.pop_front();
         }
      }
   };

   // Linear memory belongs to each wasmtime instance. The pool of memory slots
   // still bounds how many services run at once.
   struct ExecutionMemoryImpl : vm::Memory
   {
      std::span<const char> span() const override { return {}; }
   };

   struct ExecutionContextImpl : NativeFunctions, vm::Context
   {
      VMOptions                                              vmOptions;
      WasmCacheImpl&                                         cache;
      psizam::float_profile floatProfile = psizam::float_profile::strict;
      std::optional<wt::module>                              module;
      // The module belongs to the engine without an instance pool.
      bool                                                   poolless = false;
      // Reading the stack counter goes through the store, which is not const.
      mutable std::optional<wt::instance<ExecutionContextImpl>> instance;
      // Guards the interrupter, which another thread fires on timeout.
      std::mutex                                             interruptMutex;
      std::optional<wt::interrupter>                         interrupter;
      std::atomic<bool>                                      timedOut    = false;
      bool                                                   initialized = false;
      // The module's start function or its `start` export is running
      bool                                                   initializing = false;
      // How many pages of the instance's memory a counted run of verify
      // code has paid for: those its memory is made with, drawn where this
      // context is made, and those the node has found it grown by since
      // (grownPages).
      std::uint64_t pagesPaid = 0;

      ExecutionContextImpl(TransactionContext& transactionContext,
                           const VMOptions&    vmOptions,
                           WasmCacheImpl&      cache,
                           const Named&        named,
                           bool                called)
          : NativeFunctions{transactionContext.blockContext.db, transactionContext,
                            transactionContext.dbMode},
            vmOptions{vmOptions},
            cache{cache}
      {
         // What a host function reaches of the instance that called it
         // (NativeFunctions.hpp): its memory as it is now, its
         // psibase_alloc, and the stack budget the export runs on.
         callerMemory = +[](NativeFunctions& self) -> std::span<char>
         { return static_cast<ExecutionContextImpl&>(self).instance->memory(); };
         callerAlloc = +[](NativeFunctions& self, std::uint32_t size)
         { return static_cast<ExecutionContextImpl&>(self).instance->alloc(size); };
         setRemainingStack = +[](NativeFunctions& self, std::uint32_t stack)
         { static_cast<ExecutionContextImpl&>(self).instance->set_stack_remaining(stack); };
         // An index service pays for its host calls with the gas of its
         // instance (psibase/indexGas.hpp). Where no gas is counted (the
         // thread of the services that cannot fail: an engine that counts
         // none) nothing is taken.
         takeGas = [](NativeFunctions& self, std::uint64_t gas)
         { return static_cast<ExecutionContextImpl&>(self).instance->charge_fuel(gas); };
         // The gas of a counted run goes with a call between codes
         // (NativeFunctions.hpp), and a claim's run pays for its calls to
         // the node and for the pages its instance grew by.
         gasLeft = [](NativeFunctions& self)
         { return static_cast<ExecutionContextImpl&>(self).instance->fuel(); };
         setGas = [](NativeFunctions& self, std::uint64_t gas)
         { static_cast<ExecutionContextImpl&>(self).instance->set_fuel(gas); };
         claimGas       = cache.isForClaims();
         payGrownAtCall = [](NativeFunctions& self)
         { static_cast<ExecutionContextImpl&>(self).drawGrownAtCall(); };
         // Which code runs, the database its record is in and the version
         // its stored row is under: the one place every engine asks
         // (findCode, ExecutionContext.hpp). Code named by its hash runs by
         // a row made up there, of version 0, whatever version its row is
         // stored under.
         auto found = findCode(transactionContext, named, called);
         auto db    = found.db;

         code = std::move(found.code);
         // The two handles the instance starts with, before any of its code
         // runs: they follow from the account of its code row and the run
         // mode it is made in (doc/consensus/host-api.md, "The two handles
         // a service starts with"). Code named by its hash runs in a verify
         // run, which has none.
         buckets = BucketSet::startingWith(
             startingHandles(code.codeNum, transactionContext.dbMode));
         // The code itself is read only to compile it. It is hundreds of
         // kilobytes, and a context is created for every service a
         // transaction touches; reading and unpacking it each time, to then
         // take the compiled module from the cache, was a fifth of the time
         // a transfer spent in the chain. The record must still exist, so
         // that a node with the module cached and one without agree.
         const auto codeRecord = psio::encode(
             psio::key{}, codeByHashKey(code.codeHash, code.vmType, found.storedVersion));
         check(database.kvContains(db, codeRecord), Cause::code, "service code record is missing");
         std::optional<CodeByHashRow> c;
         auto                         loadCode = [&]
         {
            if (!c)
            {
               c = database.kvGet<CodeByHashRow>(
                   db, codeByHashKey(code.codeHash, code.vmType, found.storedVersion));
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
         floatProfile = *profile;
         checkStackSetting(vmOptions);

         // What the node draws from this run where it is a counted run of
         // verify code named by its hash (TransactionContext::countClaim).
         const auto draws = transactionContext.dbMode.verifyByHash() ? transactionContext.claimDraws
                                                                     : std::nullopt;
         if (draws && called)
         {
            // A CODE THE RUN CALLS DRAWS `setup` the first time the check
            // enters it (doc/consensus/claims-build.md, 4.1): here, after
            // the code was found (V2, V3) and before it is loaded. A run
            // that cannot pay is over its budget, and nothing is loaded
            // for it.
            ++transactionContext.claimCalled;
            // (which code it is, by its hash: a node's own pre-check
            // remembers the run by them, 4.5)
            transactionContext.claimCalledCodes.push_back(code.codeHash);
            transactionContext.draw(draws->setup);
         }

         auto compiled = cache.get(code.codeHash, vmOptions, code.vmVersion);
         // Loading or compiling the code is not billed to the transaction.
         std::optional<TransactionContext::BillingPause> unbilled;
         if (!compiled)
            unbilled.emplace(transactionContext);
         if (!compiled)
         {
            // The limits may have changed since the code was stored: it is
            // admitted again before it is compiled here.
            compiled = cache.obtain(code.codeHash, vmOptions, code.vmVersion, floatProfile,
                                  [&]
                                  {
                                     loadCode();
                                     // Not in memory and not stored: it has
                                     // to be compiled. Whether this run
                                     // compiles it here, waits for a compile
                                     // or does not go on is the node's rule,
                                     // the same on every engine.
                                     transactionContext.codeNotCompiled(
                                         code.codeHash, code.vmVersion,
                                         [&]
                                         {
                                            return std::span<const char>(
                                                reinterpret_cast<const char*>(c->code.data()),
                                                c->code.size());
                                         });
                                     return std::span<const std::uint8_t>(c->code);
                                  });
            cache.add(code.codeHash, vmOptions, code.vmVersion, *compiled);
         }
         module   = compiled->module;
         poolless = compiled->poolless;
         // THE PAGES AN INSTANCE IS MADE WITH ARE PAID BEFORE IT IS MADE
         // (4.1, "Memory"): for each 64 KiB page the module's memory
         // declares, the chain's page, drawn from the run here, before a
         // byte of a data segment is copied and before anything runs. The
         // number is the module's own and the same on every host: the
         // engine's library reads it from the module, whether that was
         // compiled here or loaded from its artifact
         // (wt::module::memory_pages). It is asked of the module the node
         // is about to make an instance of, and of no other code.
         if (draws || cache.isForClaims())
            pagesPaid = module->memory_pages();
         if (draws)
         {
            transactionContext.claimPages += pagesPaid;
            transactionContext.draw(static_cast<unsigned __int128>(pagesPaid) * draws->page);
         }
      }

      // What an instance that exists is given where it is entered again:
      // what the run has left, where it states an amount. ON THE ENGINES
      // THAT COUNT A CLAIM'S GAS A RUN THAT STATES NO AMOUNT HAS NONE, and
      // not what an earlier run left in the instance. (An instance that
      // is being made: `init`.)
      std::optional<std::uint64_t> given() const
      {
         if (transactionContext.fuel)
            return transactionContext.fuel;
         if (cache.isForClaims())
            return std::uint64_t{0};
         return std::nullopt;
      }

      // What the node draws for a page of this code's instance, where its
      // run is one that pays for memory by the page.
      std::optional<ClaimDraws> pageDraws() const
      {
         return cache.isForClaims() ? transactionContext.claimDraws : std::nullopt;
      }

      // The pages the instance's memory has now beyond those the run has
      // paid for, which are from here on taken as paid: how many.
      std::uint64_t grownPages()
      {
         const std::uint64_t bytes = instance->memory().size();
         const std::uint64_t pages =
             bytes / claim_draws::pageBytes + (bytes % claim_draws::pageBytes != 0);
         if (pages <= pagesPaid)
            return 0;
         const auto grown = pages - pagesPaid;
         pagesPaid        = pages;
         transactionContext.claimPages += grown;
         return grown;
      }

      // THE PAGES AN ENTRY GREW THE MEMORY BY ARE PAID WHEN THE ENTRY ENDS
      // (4.1, "Memory"), however it ended, where they were not paid before
      // (drawGrownAtCall): for each 64 KiB page the instance's memory has
      // now beyond those the run has paid for, the chain's page, drawn
      // from what the run has left. A memory does not shrink, so its size
      // at the end is the most it had. False: the run cannot pay, has
      // nothing left and is over its budget, whatever else the entry did
      // (but a run that timed out timed out: `run` says which). Called
      // after what the instance left is in the context's `fuel`.
      //
      // (NOT HERE: the gate at the `memory.grow` itself, by which the Rust
      // node ends a run at a grow it cannot cover before anything is
      // mapped. It changes no outcome and no number of a run that is
      // kept, the total a run is held to being the same wherever the draw
      // is made, and it needs more of the engine's library:
      // doc/consensus/cpp-follows.md, "The gate of grows".)
      bool paidGrown()
      {
         const auto draws = pageDraws();
         if (!draws || !instance)
            return true;
         const auto grown = grownPages();
         return grown == 0 ||
                transactionContext.pays(static_cast<unsigned __int128>(grown) * draws->page);
      }

      // THE PAGES AN INSTANCE GREW BY ARE PAID AT ITS NEXT CALL TO THE NODE
      // (4.1, "Memory"), before the call is charged or looked at: so what
      // the call does is done on gas that has paid for them, and a code the
      // call enters is given what is left after them. While an instance
      // runs the gas is the instance's: the draw is from there. A run that
      // cannot pay has none from here on and is over its budget.
      void drawGrownAtCall()
      {
         const auto draws = pageDraws();
         if (!draws)
            return;
         const auto grown = grownPages();
         if (grown == 0)
            return;
         const auto price = static_cast<unsigned __int128>(grown) * draws->page;
         if (price <= std::numeric_limits<std::uint64_t>::max() &&
             instance->charge_fuel(static_cast<std::uint64_t>(price)))
            return;
         instance->set_fuel(0);
         failClaimRunOver();
      }

      // Instantiates the service and runs its initialization with `stack`
      // bytes available: data and element segments, the module's start
      // function, then the service's `start` export.
      void init(std::uint32_t stack)
      {
         wt::instance_limits limits{
             .max_memory_bytes   = std::uint64_t(vmOptions.max_pages) * 65536,
             .max_table_elements = vmOptions.max_table_elements,
         };
         // The engine without a pool maps a memory for each instance. If
         // the system refuses the mapping, the node has failed, not the
         // service (vm::memoryReservationFailed).
         auto unpooled = [&]
         {
            try
            {
               instance.emplace(cache.engines().unpooled(floatProfile), *module, *this, limits);
            }
            catch (const wt::instantiation_error& e)
            {
               if (vm::isReservationFailure(e.what()))
                  vm::memoryReservationFailed(e.what());
               throw;
            }
         };
         if (poolless)
            unpooled();
         else
            try
            {
               instance.emplace(cache.engines().pooled(floatProfile), *module, *this, limits);
            }
            catch (const wt::instantiation_error&)
            {

            // No slot is free, or this module does not fit one. Nothing has
            // run; the engine without a pool creates the same instance, or
            // reports why none can be created.
            module = cache.unpooled(code.codeHash, vmOptions, code.vmVersion, floatProfile,
                                    *module);
            unpooled();
         }
         // AN INSTANCE OF A CLAIM ENGINE HAS NO GAS UNTIL IT IS GIVEN SOME
         // (doc/consensus/claims-build.md, 4.4, "The order of calls"). The
         // engine's library makes an instance of an engine that counts
         // with all the gas there is, and what is left of that is no gas
         // of the module's. So here, in the one function that makes an
         // instance, straight after it is made and before anything of the
         // module runs: on the engines that count a claim's gas the
         // instance is set to none, whatever the run states, and then to
         // what the run has, where it states an amount. A run that states
         // none ends at once, in the module's start function too: it is
         // not a run without a limit.
         if (cache.isForClaims())
            instance->set_fuel(0);
         // The start function and the `start` export run under the gas of
         // the call that needed the instance.
         if (transactionContext.fuel)
            instance->set_fuel(*transactionContext.fuel);
         {
            std::lock_guard lock{interruptMutex};
            interrupter.emplace(instance->make_interrupter());
            if (timedOut)
               interrupter->fire();
         }
         instance->set_stack_remaining(stack);
         // The span rule asks whether the memory is a 16-bit one
         // (NativeFunctions::bytesAt). psizam's own engines say so at each
         // host call; this engine's wrapper tells only an argument of a
         // span type, and the node's host functions take integers. A
         // 16-bit memory is the one whose storage is larger than the
         // memory the module sees. Set before anything of the module runs.
         psizam_memory16 = instance->memory_storage().size() != instance->memory().size();
         hasAlloc = instance->has_entry(wt::entry_point::alloc);
         {
            initializing = true;
            auto done    = psibase::finally{[&] { initializing = false; }};
            instance->run_start();
            // A module without `start` is initialised
            if (instance->has_entry(wt::entry_point::start))
               instance->enter(wt::entry_point::start,
                               {currentActContext->action.service.value});
         }
         initialized = true;
      }

      // The arguments of an entry, where the instance's psibase_alloc makes
      // room for them (doc/consensus/host-api.md, section 3). Of no
      // arguments nothing is placed and nothing is called: the pointer is
      // 0. The export runs inside the entry's one stack charge, and is not
      // the alloc of a host call: it may call the host. An index service
      // pays for the bytes as it is given them, as for those of an answer.
      std::uint32_t placed(std::span<const char> args)
      {
         if (args.empty())
            return 0;
         if (!instance->has_entry(wt::entry_point::alloc))
            fail(Cause::code, "no callable export named psibase_alloc");
         chargeBytes(args.size());
         const auto ptr    = instance->alloc(static_cast<std::uint32_t>(args.size()));
         const auto memory = instance->memory();
         if (ptr > memory.size() || args.size() > memory.size() - ptr)
            fail(Cause::alloc, "psibase_alloc returned a range outside the memory");
         std::memcpy(memory.data() + ptr, args.data(), args.size());
         return ptr;
      }

      // An entry that takes only where its bytes are: serve,
      // processTransaction, and x-http's recv and close. (The arguments are
      // placed before the entry is looked for, as the Rust node does: which
      // of the two a module lacks is told the same.)
      void enterWithBytes(wt::entry_point which, const Action& action)
      {
         const auto ptr = placed(action.rawData);
         instance->enter(which, {std::uint64_t{ptr}, std::uint64_t{action.rawData.size()}});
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

      template <typename F>
      void run(ActionContext& actionContext, F f)
      {
         // A call that comes back into the service while its start function
         // or its `start` export runs would make a second instance over the
         // running one. No service does it; it is refused, in the Rust
         // node's words.
         check(!initializing, Cause::code, "service was called while it was being initialized");
         auto prev         = currentActContext;
         currentActContext = &actionContext;
         // A service can be re-entered while one of its calls is suspended in
         // a host function. That outer call's remaining stack is restored when
         // this one finishes, however it finishes.
         const bool          wasInitialized = initialized;
         const std::uint32_t previousStack  = wasInitialized ? instance->stack_remaining() : 0;
         // Gas (TransactionContext::fuel) is the instance's from where it
         // is entered until that entry ends: it is given what the run has
         // left (`given`), and what it leaves is the run's again. So too
         // an instance that is entered again while a call of its own
         // waits in a host function: in a run that is counted its gas went
         // with that call (NativeFunctions' callService), and what this
         // entry leaves is handed back to the call that waits.
         auto restore = psibase::finally{[&]
                                         {
                                            currentActContext = prev;
                                            if (wasInitialized)
                                               instance->set_stack_remaining(previousStack);
                                         }};
         // What the entry left, however it ended
         auto left = [&]
         {
            if (transactionContext.fuel && instance)
               transactionContext.fuel = instance->fuel();
         };
         RecordActionTime timer{actionContext};
         try
         {
            const auto stack = actionContext.transactionContext.remainingStack;
            if (!initialized)
               init(stack);
            else
            {
               instance->set_stack_remaining(stack);
               if (const auto gas = given())
                  instance->set_fuel(*gas);
            }
            // (a test's: TransactionContext::engineFailsNext)
            if (transactionContext.engineFailsNext) [[unlikely]]
            {
               transactionContext.engineFailsNext = false;
               throw wt::error("the engine failed (as a test asked)");
            }
            f();
         }
         catch (const accounting::Cancelled&)
         {
            left();
            paidGrown();
            logFailureBacktrace();
            // A synchronous storage check can observe expiry before the
            // watchdog thread has delivered asyncTimeout to this VM.
            throw TimeoutException{};
         }
         catch (...)
         {
            left();
            const bool paid = paidGrown();
            logFailureBacktrace();
            if (timedOut)
               throw TimeoutException{};
            if (dbMode.indexThread)
               rethrowForIndexThread();
            // (a run that cannot pay for the pages it grew by is over its
            // budget, whatever the entry failed with)
            if (!paid)
               failClaimRunOver();
            throw;
         }
         left();
         if (!paidGrown())
         {
            if (timedOut)
               throw TimeoutException{};
            failClaimRunOver();
         }
      }

      // Tells the developer at this node where in the service the call that
      // just failed was (psizam keeps no frames of an earlier call). Each service on the call path logs its own frames as
      // the failure passes through it, the one that failed first. This goes to
      // the log and nowhere else: traces and state are compared between nodes,
      // and most of them do not debug.
      void logFailureBacktrace()
      {
         if (!cache.debug || !instance)
            return;
         const auto frames = instance->failure_backtrace();
         if (frames.empty())
            return;
         std::string text;
         for (std::size_t i = 0; i < frames.size(); ++i)
         {
            const auto& frame = frames[i];
            text += "\n  " + std::to_string(i) + ": " +
                    (frame.function_name.empty() ? "<unnamed>" : frame.function_name) + " (" +
                    std::to_string(frame.function_index) + ")";
            if (frame.module_offset)
            {
               char offset[32];
               std::snprintf(offset, sizeof(offset), " +0x%llx",
                             static_cast<unsigned long long>(*frame.module_offset));
               text += offset;
            }
            if (!frame.file.empty())
               text += " at " + frame.file + ":" + std::to_string(frame.line);
            // Runaway recursion is the same frame over and over.
            std::size_t same = 0;
            while (i + 1 < frames.size() &&
                   frames[i + 1].function_index == frame.function_index &&
                   frames[i + 1].module_offset == frame.module_offset)
               ++i, ++same;
            if (same)
               text += " (and " + std::to_string(same) + " more of the same)";
         }
         if (frames.size() == backtraceFrames)
            text += "\n  (outer frames not shown)";
         PSIBASE_LOG(loggers::generic::get(), warning)
             << "service " << code.codeNum.str() << " failed here (wasm frames, innermost first):"
             << text;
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

   namespace
   {
      Runtimes::Runtimes(bool debug, Counts counts)
          : pooledStrict{pooledRuntime(psizam::float_profile::strict, debug, counts)},
            pooledPerformance{pooledRuntime(psizam::float_profile::performance, debug, counts)},
            unpooledStrict{engineOptions(psizam::float_profile::strict, debug, false, counts)},
            unpooledPerformance{
                engineOptions(psizam::float_profile::performance, debug, false, counts)}
      {
         if (counts == Counts::claimGas)
         {
            // One table for the four: each was given the same entries, and
            // each says the same of what it counts by.
            costs = unpooledStrict.operator_costs();
            for (auto* runtime : {&pooledStrict, &pooledPerformance, &unpooledPerformance})
               if (runtime->operator_costs() != costs)
                  throw std::runtime_error(
                      "the engines of a claim's run do not count by one table of costs");
         }
         // The list every engine registers and admission checks imports
         // against (NativeHostFunctions.hpp). The signature wasmtime derives
         // for each must be the admission table's, or the node does not
         // start.
         auto check = [](const wt::abi::PzwtImport& import)
         {
            auto encoded = [](const std::uint8_t* types, std::size_t count)
            {
               // wasmtime_backend.hpp numbers i32, i64, f32, f64 from 0; a
               // module encodes them as 0x7f down to 0x7c.
               std::vector<std::uint8_t> result;
               for (std::size_t i = 0; i < count; ++i)
                  result.push_back(static_cast<std::uint8_t>(0x7f - types[i]));
               return result;
            };
            checkNativeHostFunction("wasmtime", {import.name, import.name_len},
                                    encoded(import.params, import.params_len),
                                    encoded(import.results, import.results_len));
         };
         std::size_t count = 0;
#define PSIBASE_HOST_FUNCTION(name)                                                  \
   check(wt::detail::make_import<ExecutionContextImpl, &ExecutionContextImpl::name>( \
       &ExecutionContextImpl::name, "env", #name));                                  \
   ++count;
         PSIBASE_ALL_HOST_FUNCTIONS(PSIBASE_HOST_FUNCTION)
#undef PSIBASE_HOST_FUNCTION
         checkNativeHostFunctionCount("wasmtime", count);
         // Both engines of a profile import the same host functions.
         for (auto* runtime :
              {&pooledStrict, &pooledPerformance, &unpooledStrict, &unpooledPerformance})
         {
            auto& rt = *runtime;
#define PSIBASE_HOST_FUNCTION(name) rt.add<&ExecutionContextImpl::name>("env", #name);
            PSIBASE_ALL_HOST_FUNCTIONS(PSIBASE_HOST_FUNCTION)
#undef PSIBASE_HOST_FUNCTION
            rt.link();
         }
      }

      Runtimes& runtimes(bool debug, Counts counts)
      {
         if (counts == Counts::indexGas)
         {
            if (debug)
            {
               static Runtimes debugging{true, Counts::indexGas};
               return debugging;
            }
            static Runtimes plain{false, Counts::indexGas};
            return plain;
         }
         if (counts == Counts::claimGas)
         {
            if (debug)
            {
               static Runtimes debugging{true, Counts::claimGas};
               return debugging;
            }
            static Runtimes plain{false, Counts::claimGas};
            return plain;
         }
         if (debug)
         {
            static Runtimes debugging{true, Counts::nothing};
            return debugging;
         }
         static Runtimes plain{false, Counts::nothing};
         return plain;
      }
   }  // namespace

   // Makes the engines the node is about to use, so that one it cannot make
   // stops the node as it starts rather than at its first transaction.
   static void registerHostFunctions()
   {
      runtimes(vm::serviceDebugging());
   }

   std::uint32_t ExecutionContextImpl::remainingStack() const
   {
      return instance ? instance->stack_remaining()
                            : transactionContext.remainingStack;
   }

   void ExecutionContextImpl::execProcessTransaction(ActionContext& actionContext)
   {
      run(actionContext,
          [&] { enterWithBytes(wt::entry_point::process_transaction, actionContext.action); });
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

      run(actionContext,
          [&]
          {
             // The entry points were found, and their signatures checked,
             // when the module was compiled: entering one looks nothing up
             // by name.
             const auto& action = actionContext.action;
             const auto  ptr    = placed(action.rawData);
             instance->enter(wt::entry_point::called,
                             {action.sender.value, action.service.value, action.method.value,
                              std::uint64_t{ptr}, std::uint64_t{action.rawData.size()}});
          });
   }

   void ExecutionContextImpl::execServe(ActionContext& actionContext)
   {
      run(actionContext, [&] { enterWithBytes(wt::entry_point::serve, actionContext.action); });
   }

   void ExecutionContextImpl::exec(ActionContext& actionContext, std::string_view fn)
   {
      run(actionContext,
          [&]
          {
             // An export entered by name is x-http's recv or close, which
             // take their bytes as every entry does, or a callback: rare,
             // looked up by name, taking nothing and returning nothing.
             if (fn == "recv")
                return enterWithBytes(wt::entry_point::recv, actionContext.action);
             if (fn == "close")
                return enterWithBytes(wt::entry_point::close, actionContext.action);
             instance->call<void>(fn);
          });
   }

   void ExecutionContextImpl::asyncTimeout()
   {
      timedOut = true;
      std::lock_guard lock{interruptMutex};
      if (interrupter)
         interrupter->fire();
   }

   const vm::Engine& engine()
   {
      static const vm::Engine result{
          "wasmtime",
          &registerHostFunctions,
          +[](std::uint32_t                   cacheSize,
              std::shared_ptr<NativeAotCache> artifacts) -> std::shared_ptr<vm::Cache>
          { return std::make_shared<WasmCacheImpl>(cacheSize, std::move(artifacts)); },
          +[]() -> std::unique_ptr<vm::Memory> { return std::make_unique<ExecutionMemoryImpl>(); },
          +[](TransactionContext& transactionContext, const VMOptions& vmOptions, vm::Memory&,
              vm::Cache& cache, const Named& named, bool called) -> std::unique_ptr<vm::Context>
          {
             return std::make_unique<ExecutionContextImpl>(
                 transactionContext, vmOptions, static_cast<WasmCacheImpl&>(cache), named, called);
          },
          true,
          +[](std::uint32_t                   cacheSize,
              std::shared_ptr<NativeAotCache> artifacts) -> std::shared_ptr<vm::Cache>
          {
             return std::make_shared<WasmCacheImpl>(cacheSize, std::move(artifacts),
                                                    Counts::indexGas);
          },
          +[](std::uint32_t                   cacheSize,
              std::shared_ptr<NativeAotCache> artifacts) -> std::shared_ptr<vm::Cache>
          {
             return std::make_shared<WasmCacheImpl>(cacheSize, std::move(artifacts),
                                                    Counts::claimGas);
          }};
      return result;
   }
}  // namespace psibase::vm_wasmtime

namespace psibase
{
   std::optional<Cause> causeInFlight() noexcept
   {
      try
      {
         throw;
      }
      catch (const Failure& e)
      {
         return e.cause;
      }
      catch (const TimeoutException&)
      {
         return Cause::timeout;
      }
      catch (const wt::trap& e)
      {
         return e.kind == wt::trap_kind::stack_overflow ? Cause::stack : Cause::trap;
      }
      catch (const wt::host_memory_error&)
      {
         return Cause::argument;
      }
      catch (const wt::instantiation_error&)
      {
         return Cause::node;
      }
      catch (const wt::compile_cancelled&)
      {
         return Cause::node;
      }
      catch (const wt::error& e)
      {
         // (the texts of the wrapper for an export it cannot call:
         // psizam/wasmtime_backend.hpp)
         const std::string_view what = e.what();
         if (what.starts_with("no callable export named ") || what.starts_with("export "))
            return Cause::code;
         return Cause::node;
      }
      catch (const EngineFailure&)
      {
         return Cause::node;
      }
      catch (const StoreFailure&)
      {
         return Cause::node;
      }
      catch (...)
      {
         return std::nullopt;
      }
   }

   void rethrowForIndexThread()
   {
      try
      {
         throw;
      }
      catch (const wt::trap&)
      {
         throw;
      }
      catch (const wt::host_memory_error&)
      {
         throw;
      }
      catch (const wt::instantiation_error& e)
      {
         throw EngineFailure(e.what());
      }
      catch (const wt::compile_cancelled& e)
      {
         throw EngineFailure(e.what());
      }
      catch (const wt::error& e)
      {
         // (the texts of the wrapper for an export it cannot call:
         // psizam/wasmtime_backend.hpp)
         const std::string_view what = e.what();
         if (what.starts_with("no callable export named ") || what.starts_with("export "))
            throw;
         throw EngineFailure(e.what());
      }
   }
}  // namespace psibase
