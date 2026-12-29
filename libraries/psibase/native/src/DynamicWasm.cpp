#include <psibase/DynamicWasm.hpp>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/VmEngine.hpp>
#include <psibase/WasmtimeHost.hpp>
#include <psibase/crypto.hpp>
#include <psibase/finally.hpp>

#include <algorithm>
#include <condition_variable>
#include <future>
#include <list>
#include <map>
#include <mutex>
#include <optional>
#include <tuple>

namespace psibase
{
   namespace
   {
      namespace wt = psizam::wasmtime;

      // Consensus limits and fuel charges mirror psizam::engine::dynamic
      // in the Rust node. Fuel covers initialization as well as called.
      constexpr std::size_t      maxCode   = 65536;
      constexpr std::size_t      maxInput  = 65536;
      constexpr std::size_t      maxOutput = 4096;
      constexpr std::uint32_t    maxPages  = 16;
      constexpr std::uint64_t    maxFuel   = 400'000'000;
      constexpr std::string_view imports[] = {"getCurrentAction", "getResult", "setRetval",
                                              "sha256"};

      struct DynamicHost
      {
         std::span<const char>            input;
         std::span<const char>            result;
         std::optional<std::vector<char>> output;
         wt::instance<DynamicHost>*       instance = nullptr;

         void charge(std::uint64_t extra)
         {
            check(instance->charge_fuel(500 + extra), "dynamic Wasm host call ran out of fuel");
         }

         std::uint32_t getCurrentAction()
         {
            charge(0);
            result = input;
            return result.size();
         }

         std::uint32_t getResult(std::span<char> dest, std::uint32_t offset)
         {
            auto n = offset < result.size() ? std::min(dest.size(), result.size() - offset) : 0;
            charge(n);
            if (n)
               std::copy_n(result.data() + offset, n, dest.data());
            return result.size();
         }

         void setRetval(std::span<const char> data)
         {
            check(data.size() <= maxOutput && !output, "invalid dynamic Wasm result");
            charge(data.size());
            output.emplace(data.begin(), data.end());
            result = {};
         }

         void sha256(std::span<const char> data, psizam::detail::argument_proxy<Checksum256*> out)
         {
            charge(10 * data.size());
            *out = psibase::sha256(data.data(), data.size());
         }
      };

      using Runtime = wt::runtime<DynamicHost>;

      // This engine and linker are independent of the installed service
      // cache and its choice of engine. Use the same metered Wasmtime for
      // every child, with no pool limit depending on concurrent activity.
      Runtime makeRuntime(wt::float_profile profile)
      {
         wt::engine_options options;
         options.features           = vm_wasmtime::wasmFeatures;
         options.fp                 = profile;
         options.native_stack       = vm_wasmtime::serviceNativeStackBytes;
         options.epoch_interruption = true;
         options.fuel               = true;
         Runtime runtime{options};
         runtime.add<&DynamicHost::getCurrentAction>("env", "getCurrentAction");
         runtime.add<&DynamicHost::getResult>("env", "getResult");
         runtime.add<&DynamicHost::setRetval>("env", "setRetval");
         runtime.add<&DynamicHost::sha256>("env", "sha256");
         runtime.link();
         return runtime;
      }

      Runtime& runtimeFor(std::uint8_t version)
      {
         auto profile = nativeFloatProfile(version);
         check(profile.has_value(), "unsupported dynamic Wasm version");
         if (*profile == psizam::float_profile::strict)
         {
            static auto strict = makeRuntime(wt::float_profile::strict);
            return strict;
         }
         static auto performance = makeRuntime(wt::float_profile::performance);
         return performance;
      }

      // Local policy. Keep only compiled code, never a store, memory or
      // persistent artifact. Hits do not wait for a compilation. Requests
      // for the same code share the in-flight result, including a refusal.
      using Key = std::tuple<Checksum256, VMOptions, std::uint8_t>;
      struct Cache
      {
         static constexpr std::size_t maxBytes    = 64 << 20;
         static constexpr std::size_t maxEntries  = 256;
         static constexpr std::size_t maxCompiles = 2;
         struct Entry
         {
            Key         key;
            wt::module  module;
            std::size_t size;
         };
         std::list<Entry>                              ready;
         std::size_t                                   bytes = 0;
         std::map<Key, std::shared_future<wt::module>> pending;
         std::mutex                                    mutex;
         std::condition_variable                       available;

         wt::module obtain(const Key& key, auto compile)
         {
            std::unique_lock lock{mutex};
            for (;;)
            {
               if (auto found = std::ranges::find(ready, key, &Entry::key); found != ready.end())
               {
                  ready.splice(ready.end(), ready, found);
                  return found->module;
               }
               if (auto found = pending.find(key); found != pending.end())
               {
                  auto result = found->second;
                  lock.unlock();
                  return result.get();
               }
               if (pending.size() < maxCompiles)
                  break;
               available.wait(lock);
            }

            std::promise<wt::module> result;
            pending.emplace(key, result.get_future().share());
            lock.unlock();
            auto finish = psibase::finally{[&]
                                           {
                                              if (!lock.owns_lock())
                                                 lock.lock();
                                              pending.erase(key);
                                              available.notify_all();
                                           }};
            try
            {
               auto module = compile();
               // The shim exposes the module image through serialization.
               auto size = module.serialize().size();
               if (size <= maxBytes)
               {
                  lock.lock();
                  ready.push_back({key, module, size});
                  bytes += size;
                  while (ready.size() > maxEntries || bytes > maxBytes)
                  {
                     bytes -= ready.front().size;
                     ready.pop_front();
                  }
               }
               result.set_value(module);
               return module;
            }
            catch (...)
            {
               result.set_exception(std::current_exception());
               throw;
            }
         }
      };
   }  // namespace

   std::vector<char> executeDynamicWasm(std::span<const char> wasm,
                                        std::span<const char> input,
                                        const VMOptions&      options,
                                        std::uint8_t          vmVersion,
                                        std::uint32_t         stack,
                                        std::uint64_t         fuel,
                                        TransactionContext*   transaction)
   {
      check(!wasm.empty() && wasm.size() <= maxCode && input.size() <= maxInput && fuel &&
                fuel <= maxFuel,
            "dynamic Wasm request exceeds limits");
      checkVMOptionCeilings(options);
      auto& runtime    = runtimeFor(vmVersion);
      auto  limits     = options;
      limits.max_pages = std::min(limits.max_pages, maxPages);

      static Cache cache;
      auto         module = cache.obtain(
          {sha256(wasm.data(), wasm.size()), options, vmVersion},
          [&]
          {
             std::span code{reinterpret_cast<const std::uint8_t*>(wasm.data()), wasm.size()};
             auto      admitted = admitNativeWasm(code, limits, vmVersion, false, imports);
             return runtime.compile_metered(code, admitted.costs);
          });

      DynamicHost         host{.input = input};
      wt::instance_limits bounds{
          .max_memory_bytes   = std::uint64_t(limits.max_pages) * 65536,
          .max_table_elements = limits.max_table_elements,
      };
      try
      {
         wt::instance<DynamicHost> child{runtime, module, host, bounds};
         host.instance = &child;
         child.set_fuel(fuel);
         if (transaction)
            transaction->watchVerifyWasm([interrupt = child.make_interrupter()]
                                         { interrupt.fire(); });
         auto unwatch = psibase::finally{[&]
                                         {
                                            if (transaction)
                                               transaction->watchVerifyWasm({});
                                         }};
         child.set_stack_remaining(std::min(stack, options.max_stack_bytes));
         child.run_start();
         child.enter(wt::entry_point::start, 0);
         child.enter(wt::entry_point::called, 0, 0);
         return host.output ? std::move(*host.output) : std::vector<char>{};
      }
      catch (const wt::instantiation_error& e)
      {
         if (vm::isReservationFailure(e.what()))
            vm::memoryReservationFailed(e.what());
         throw;
      }
   }
}  // namespace psibase
