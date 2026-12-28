#include <algorithm>
#include <atomic>
#include <bit>
#include <chrono>
#include <condition_variable>
#include <mutex>
#include <catch2/catch_all.hpp>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <functional>
#include <future>
#include <initializer_list>
#include <limits>
#include <map>
#include <memory>
#include <optional>
#include <psibase/indexGas.hpp>
#include <psibase/UiEvents.hpp>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/NativeAotCache.hpp>
#include <psibase/NativeFunctions.hpp>
#include <psibase/NativeHostFunctions.hpp>
#include <psibase/Prover.hpp>
#include <psibase/ActionContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/finally.hpp>
#include <psibase/indexRequests.hpp>
#include <psibase/vault.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>
#include <psibase/VmEngine.hpp>
#include <psibase/NativeVM.hpp>
#include <psizam/debug/debug.hpp>
#include <rapidjson/document.h>
#include <set>
#include <thread>
#include "HostOfATest.hpp"
#include "TempDirectory.hpp"

namespace
{
   struct TrackedHostFailure : std::runtime_error
   {
      std::shared_ptr<int> payload;
      explicit TrackedHostFailure(std::shared_ptr<int> value)
          : std::runtime_error("host exception"), payload(std::move(value))
      {
      }
   };

   struct Host
   {
      unsigned                                  spans      = 0;
      unsigned                                  writes     = 0;
      unsigned                                  destructed = 0;
      std::string                               seen;
      std::function<std::int32_t(std::int32_t)> nested;
      std::weak_ptr<int> failurePayload;
      std::uint64_t span(std::span<const char> value, std::uint32_t salt)
      {
         ++spans;
         if (!value.empty())
            seen.assign(value.data(), value.size());
         return value.size() + salt;
      }
      void write(psizam::detail::argument_proxy<std::uint64_t*> value)
      {
         ++writes;
         *value = 0x1122334455667788ull;
      }
      std::int32_t call(std::int32_t value) { return nested(value); }
      void         fail()
      {
         auto cleanup = psibase::finally{[&] { ++destructed; }};
         auto payload = std::make_shared<int>(1);
         failurePayload = payload;
         throw TrackedHostFailure(std::move(payload));
      }
      double nan() { return std::bit_cast<double>(0x7ff0000000000001ull); }
   };
   using Functions = psizam::registered_host_functions<Host>;
   using Backend   = psizam::backend<Functions,
                                     psibase::NativeVM,
                                     psibase::NativeVMOptions,
                                     psizam::debug::debug_instr_map>;

   struct Runtime
   {
      psibase::NativeVMOptions      options;
      psizam::wasm_allocator        memory;
      psizam::wasm_code             code;
      Backend                       backend;
      Host                          host;
      psizam::detail::stack_manager stack;

      static psizam::wasm_code load(const psibase::NativeVMOptions& options)
      {
         static const bool registered = []
         {
            Functions::add<&Host::span>("env", "span");
            Functions::add<&Host::write>("env", "write");
            Functions::add<&Host::call>("env", "nested");
            Functions::add<&Host::fail>("env", "throw");
            Functions::add<&Host::nan>("env", "nan");
            return true;
         }();
         (void)registered;
         auto result = psizam::read_wasm(PSIBASE_PSIZAM_POLICY_WASM);
         psibase::validateNativeWasm(result, options);
         return result;
      }
      explicit Runtime(psibase::VMOptions values = {})
          : options(values), code(load(options)), backend(code, nullptr, options)
      {
         backend.set_wasm_allocator(&memory);
         backend.initialize(stack, &host);
      }
      auto run(std::string_view function)
      {
         return backend.get_context().template execute<psizam::type_converter<Host>>(
             stack, &host, psizam::detail::jit_visitor{backend.get_context()},
             backend.get_module().get_exported_function(function));
      }
      std::uint64_t integer(std::string_view name)
      {
         auto result = run(name);
         REQUIRE(result.has_value());
         if (result->template is_a<psizam::detail::i32_const_t>())
            return result->to_ui32();
         REQUIRE(result->template is_a<psizam::detail::i64_const_t>());
         return result->to_ui64();
      }
   };
}  // namespace

TEST_CASE("Native psizam policy forwards every serialized VM option")
{
   psibase::VMOptions       chain{4321, 2, 3, 32768};
   psibase::NativeVMOptions options(chain);
   CHECK(psio::to_pssz(static_cast<const psibase::VMOptions&>(options)) == psio::to_pssz(chain));
   CHECK(options.max_mutable_global_bytes == 4321);
   CHECK(options.max_pages == 2);
   CHECK(options.max_table_elements == 3);
   CHECK(options.max_stack_bytes == 32768);
   STATIC_REQUIRE(!psibase::NativeVMOptions::gas_metering);
   STATIC_REQUIRE(psibase::NativeVMOptions::fp == psizam::fp_mode::softfloat);
   STATIC_REQUIRE(psibase::NativeVMOptions::memory_mode == psizam::mem_safety::guarded);
   chain.max_pages = 65537;
   CHECK_THROWS(psibase::NativeVMOptions(chain));
   chain.max_pages       = 1;
   chain.max_stack_bytes = 0xffffffffu;
   CHECK_THROWS(psibase::NativeVMOptions(chain));
}

TEST_CASE("Native declaration preflight rejects unsupported resource and import models")
{
   const std::vector<std::vector<std::uint8_t>> invalid = {
       {5, 3, 2, 0, 0},                   // two memories
       {5, 4, 1, 3, 1, 2},                // shared memory
       {5, 3, 1, 4, 1},                   // memory64
       {4, 4, 1, 0x6f, 0, 0},             // externref table
       {2, 7, 1, 0, 0, 2, 0, 1, 0},       // imported memory
       {13, 1, 0},                        // exception tags
       {5, 0xff, 0xff, 0xff, 0xff, 0x10}  // overflowing section length
   };
   for (const auto& suffix : invalid)
   {
      std::vector<std::uint8_t> code{0, 'a', 's', 'm', 1, 0, 0, 0};
      code.insert(code.end(), suffix.begin(), suffix.end());
      CHECK_THROWS(psibase::validateNativeWasm(code, psibase::NativeVMOptions({})));
   }
}

namespace
{
   struct AllowedProposals : psibase::NativeVMOptions
   {
      static constexpr bool enable_atomics = true;
      static constexpr bool enable_relaxed_simd = true;
      static constexpr bool enable_tail_calls = true;
      AllowedProposals() : NativeVMOptions({}) {}
   };
}

TEST_CASE("Native engines share the explicit supported proposal profile")
{
   // A valid () -> () function, with no imports or exported host ABI.
   auto make = [](std::vector<uint8_t> instructions)
   {
      std::vector<uint8_t> body{0};  // zero local declarations
      body.insert(body.end(), instructions.begin(), instructions.end());
      body.push_back(0x0b);
      REQUIRE(body.size() < 126);
      psizam::wasm_code code{0, 'a', 's', 'm', 1, 0, 0, 0,
                             1, 4, 1, 0x60, 0, 0, 3, 2, 1, 0,
                             10, static_cast<uint8_t>(body.size() + 2), 1,
                             static_cast<uint8_t>(body.size())};
      code.insert(code.end(), body.begin(), body.end());
      return code;
   };
   std::vector<std::vector<uint8_t>> functions{
       {0xfe, 3, 0},  // atomic.fence
       {0x12, 0}      // return_call to the valid () -> () self function
   };
   std::vector<uint8_t> swizzle;
   for (int i = 0; i < 2; ++i)
   {
      swizzle.insert(swizzle.end(), {0xfd, 0x0c});  // v128.const
      swizzle.insert(swizzle.end(), 16, 0);
   }
   swizzle.insert(swizzle.end(), {0xfd, 0x80, 2, 0x1a});  // relaxed_swizzle; drop
   functions.push_back(std::move(swizzle));
   const std::array enabled{psibase::NativeVMOptions::enable_atomics,
                            psibase::NativeVMOptions::enable_tail_calls,
                            psibase::NativeVMOptions::enable_relaxed_simd};
   for (size_t i = 0; i < functions.size(); ++i)
   {
      auto code = make(functions[i]);
      using Validator = psizam::backend<std::nullptr_t, psizam::null_backend, AllowedProposals>;
      REQUIRE_NOTHROW(Validator(code, nullptr, AllowedProposals{}));
      if (enabled[i])
         CHECK_NOTHROW(Backend(code, nullptr, psibase::NativeVMOptions({})));
      else
         CHECK_THROWS_AS(Backend(code, nullptr, psibase::NativeVMOptions({})),
                         psizam::wasm_parse_exception);
   }
}

TEST_CASE("Registered native spans and unaligned pointer proxies keep their WASM ABI")
{
   Runtime runtime;
   CHECK(runtime.integer("span") == 20);
   CHECK(runtime.host.seen == "abc");
   CHECK(runtime.integer("empty") == 9);
   CHECK(runtime.integer("write") == 0x1122334455667788ull);
   CHECK(runtime.host.writes == 1);
   CHECK_THROWS(runtime.run("span-oob"));
   CHECK(runtime.host.spans == 2);
   CHECK_THROWS(runtime.run("write-oob"));
   CHECK(runtime.host.writes == 1);
}

TEST_CASE("Native memory and table growth remain inside the chain configuration")
{
   Runtime runtime({1024, 2, 3, 65536});
   CHECK(runtime.integer("grow") == 1);
   CHECK(runtime.integer("grow") == 0xffffffffu);
   CHECK(runtime.integer("grow-table") == 0xffffffffu);
   Runtime fixed({1024, 1, 1, 65536});
   CHECK(fixed.integer("indirect") == 42);
   CHECK(fixed.integer("grow-table") == 0xffffffffu);
   CHECK(fixed.integer("indirect") == 42);
}

TEST_CASE("Backend reuse resets memory globals and table state")
{
   Runtime runtime;
   CHECK(runtime.integer("counter") == 8);
   runtime.run("dirty");
   CHECK(runtime.integer("first-byte") == 120);
   runtime.backend.initialize(runtime.stack, &runtime.host);
   CHECK(runtime.integer("counter") == 8);
   CHECK(runtime.integer("first-byte") == 'a');
}

TEST_CASE("Nested native calls preserve outer memory stack and return values")
{
   Runtime runtime;
   runtime.host.nested = [&](std::int32_t input)
   {
      auto result = runtime.backend.get_context().template execute<psizam::type_converter<Host>>(
          runtime.stack, &runtime.host, psizam::detail::jit_visitor{runtime.backend.get_context()},
          runtime.backend.get_module().get_exported_function("inner"), input);
      return result->to_i32();
   };
   CHECK(runtime.integer("nested") == 43);
   CHECK(runtime.integer("first-byte") == 'a');
}

TEST_CASE("Host exceptions unwind native objects and the backend remains reusable")
{
   Runtime runtime;
   CHECK_THROWS_WITH(runtime.run("throw"), "host exception");
   CHECK(runtime.host.destructed == 1);
   CHECK(runtime.host.failurePayload.expired());
   runtime.backend.get_context().set_max_call_depth(runtime.options.max_stack_bytes);
   CHECK(runtime.integer("value") == 42);
}

#if defined(PSIBASE_VM_LLVM_AOT)
TEST_CASE("LLVM raw host trampolines release caught exception ownership")
{
   Runtime runtime;
   CHECK(runtime.integer("value") == 42);
   auto& context = runtime.backend.get_context();
   psizam::host_trampoline_t raw[] = {
       +[](void*, psizam::native_value* args, char*) -> psizam::native_value
       {
          reinterpret_cast<Host*>(args[0].i64)->fail();
          return {};
       }};
   auto previous = context._host_trampoline_ptrs;
   auto restore = psibase::finally{[&] { context._host_trampoline_ptrs = previous; }};
   context._host_trampoline_ptrs = raw;
   psizam::native_value argument{reinterpret_cast<uint64_t>(&runtime.host)};
   auto invoke = [&]
   {
      psizam::detail::invoke_with_signal_handler(
          [&] { __psizam_call_host(&context, 0, &argument, 1); },
          [](int) { throw std::runtime_error("unexpected signal in raw host callback"); },
          runtime.backend.get_module().allocator, &runtime.memory);
   };
   // This callback throws normally into the LLVM helper's own exception
   // boundary, instead of escaping inside the registered-host trampoline.
   CHECK_THROWS_WITH(invoke(), "host exception");
   CHECK(runtime.host.destructed == 1);
   CHECK(runtime.host.failurePayload.expired());
   CHECK(psizam::detail::saved_exception == nullptr);
}
#endif

TEST_CASE("Native psizam enforces byte stack limits and deterministic floating point")
{
   Runtime runtime({1024, 1, 3, 8192});
   CHECK_THROWS(runtime.run("recurse"));
   runtime.backend.get_context().set_max_call_depth(runtime.options.max_stack_bytes);
   CHECK(runtime.integer("nan") == 0x7ff8000000000000ull);
   CHECK(runtime.integer("fp") == 0x8000000000000000ull);
}

TEST_CASE("CPU watchdog cancellation uses executing-thread TLS and permits cache reuse")
{
   Runtime runtime;
   auto&   timedOut = psizam::detail::timed_run_has_timed_out;
   REQUIRE_FALSE(timedOut.load());
   auto restore = psibase::finally{[&]
                                {
                                   runtime.backend.get_module().allocator.enable_code(true);
                                   timedOut = false;
                                }};
   {
      psibase::WatchdogManager manager;
      psibase::Watchdog        watchdog(manager,
                                        [&]
                                        {
                                    timedOut = true;
                                    runtime.backend.get_module().allocator.disable_code();
                                        });
      watchdog.setLimit(std::chrono::milliseconds(20));
      CHECK_THROWS(runtime.run("loop"));
      CHECK(timedOut.load());
   }
   runtime.backend.get_module().allocator.enable_code(true);
   timedOut = false;
   runtime.backend.get_context().set_max_call_depth(runtime.options.max_stack_bytes);
   CHECK(runtime.integer("value") == 42);
}

TEST_CASE("Explicit traps retain live mapped frames and isolate nested runtimes")
{
   Runtime outer;
   Runtime inner;
   struct Observation
   {
      Runtime* runtime;
      unsigned accepted = 0;
      unsigned ignored  = 0;
      unsigned mapped   = 0;
      unsigned failures = 0;
   } observation{&outer};
   REQUIRE(psizam::detail::trap_observer == nullptr);
   {
      psizam::detail::scoped_trap_observer observer{
          +[](const char* message, void* data) noexcept
          {
             auto& value   = *static_cast<Observation*>(data);
             auto& backend = value.runtime->backend;
             if (psizam::detail::active_code_allocator != &backend.get_module().allocator)
             {
                ++value.ignored;
                return;
             }
             ++value.accepted;
             if (std::string_view(message) != "unreachable")
                ++value.failures;
             void* frames[64];
             int   count = backend.get_context().backtrace(frames, 64, nullptr);
             for (int i = 0; i < count; ++i)
                if (backend.get_debug().translate(frames[i]) != 0xffffffffu)
                   ++value.mapped;
             try
             {
                throw std::runtime_error("diagnostic failure");
             }
             catch (...)
             {
             }
          },
          &observation};
      CHECK_THROWS_WITH(inner.run("trap"), "unreachable");
      CHECK(observation.ignored == 1);
      CHECK(observation.accepted == 0);
      CHECK_THROWS_WITH(outer.run("trap"), "unreachable");
      CHECK(observation.accepted == 1);
      CHECK(observation.failures == 0);
      CHECK(observation.mapped > 0);
   }
   CHECK(psizam::detail::trap_observer == nullptr);
   CHECK(psizam::detail::trap_observer_data == nullptr);
   CHECK(psizam::detail::active_code_allocator == nullptr);
   outer.backend.get_context().set_max_call_depth(outer.options.max_stack_bytes);
   CHECK(outer.integer("value") == 42);
}

TEST_CASE("Watchdog completion and destruction cannot cancel the next backend owner")
{
   Runtime                  runtime;
   psibase::WatchdogManager manager;
   auto&                    timedOut = psizam::detail::timed_run_has_timed_out;
   auto                     restore  = psibase::finally{[&]
                                                     {
                                   runtime.backend.get_module().allocator.enable_code(true);
                                   timedOut = false;
                                                     }};
   for (unsigned i = 0; i < 40; ++i)
   {
      // A watchdog holds the same exclusive backend as a transaction; removal
      // joins an in-flight handler through the manager lock before cache return.
      {
         psibase::Watchdog watchdog(manager,
                                    [&]
                                    {
                                       timedOut = true;
                                       runtime.backend.get_module().allocator.disable_code();
                                    });
         watchdog.setLimit(std::chrono::nanoseconds(1));
         try
         {
            runtime.run("value");
         }
         catch (const psizam::timeout_exception&)
         {
         }
         catch (const psizam::wasm_memory_exception&)
         {
            // A direct context call reports the revoked code pages as a fault;
            // only the timed-run wrapper renames it.
            CHECK(timedOut.load());
         }
      }
      runtime.backend.get_module().allocator.enable_code(true);
      timedOut = false;
      runtime.backend.get_context().set_max_call_depth(runtime.options.max_stack_bytes);
      runtime.backend.initialize(runtime.stack, &runtime.host);
      CHECK(runtime.integer("value") == 42);
      CHECK_FALSE(timedOut.load());
   }
}

namespace
{
   struct NativeService
   {
      TempDirectory              directory;
      psibase::SharedDatabase    database{directory.path,
                                          {64ull << 20, 64ull << 20, 64ull << 20, 64ull << 20}};
      psibase::WasmCache         cache;
      psibase::SystemContext     system{database,
                                        cache,
                                        {},
                                        std::make_shared<psibase::WatchdogManager>(),
                                        std::make_shared<psibase::Sockets>(database)};
      psibase::BlockContext      block{system, database.getHead(), database.createWriter(), true};
      psibase::AccountNumber     service{"vm-test"};
      psibase::AccountNumber     peer{"vm-peer"};
      psibase::SignedTransaction signedTransaction;
      psibase::TransactionTrace  trace;

      // Compiled modules go to the directory `artifacts`, or to the user's
      // cache if it is empty.
      explicit NativeService(const std::filesystem::path& artifacts = {}) : cache{4, artifacts}
      {
         initialize();
      }
      explicit NativeService(std::shared_ptr<psibase::NativeAotCache> artifacts)
          : cache{4, std::move(artifacts)}
      {
         initialize();
      }
      void initialize()
      {
         REQUIRE(service.str() == "vm-test");
         REQUIRE(peer.str() == "vm-peer");
         REQUIRE(service != peer);
         static const bool registered = []
         {
            psibase::ExecutionContext::registerHostFunctions();
            return true;
         }();
         (void)registered;
         auto code = psizam::read_wasm(PSIBASE_PSIZAM_SERVICE_WASM);
         // The service calls its peer by its number, which the test gives it:
         // the module has eight bytes for it.
         {
            const std::string_view marker = "PSIZPEER";
            auto slot = std::search(code.begin(), code.end(), marker.begin(), marker.end());
            REQUIRE(slot != code.end());
            REQUIRE(std::search(slot + 1, code.end(), marker.begin(), marker.end()) == code.end());
            std::memcpy(std::addressof(*slot), &peer.value, sizeof(peer.value));
         }
         // A service's write of a code row is held to the claims of the
         // state's consensus, which the status row has
         // (checkClaimedCodeStays). The node writes that row before any
         // service runs; this block is never started, so the fixture does.
         {
            psibase::StatusRow status;
            block.db.kvPut(status.db, status.key(), status);
         }
         for (auto account : {service, peer})
         {
            // The alt-context probes call the peer in callback and subjective
            // mode, which a code row has to allow (gofractally/psibase#2416).
            psibase::CodeRow row{.codeNum = account,
                                 .flags = (account == service ? psibase::CodeRow::isPrivileged : 0) |
                                          psibase::CodeRow::allowCallbackMode |
                                          psibase::CodeRow::allowSubjectiveMode};
            block.db.kvPut(row.db, row.key(), row);
            const auto stated = psibase::compressCode(
                {reinterpret_cast<const char*>(code.data()), code.size()}, true);
            psibase::setCode(block.db, account, 0, 0, stated.inflatedSize, stated.code);
         }
      }
      psibase::Action action(std::uint64_t sender = 0) const
      {
         return {.sender = psibase::AccountNumber{sender}, .service = service};
      }
      psibase::ActionTrace run(psibase::TransactionContext& transaction, std::uint64_t sender = 0)
      {
         psibase::ActionTrace result;
         transaction.execNonTrxAction(0, action(sender), result);
         return result;
      }
      psibase::ActionTrace called(psibase::TransactionContext& transaction,
                                  psibase::AccountNumber       account)
      {
         auto request    = action();
         request.service = account;
         psibase::ActionTrace result;
         transaction.execCalledAction(0, request, result);
         return result;
      }
      static std::uint32_t value(const psibase::ActionTrace& trace)
      {
         REQUIRE(trace.rawRetval.size() == 4);
         std::uint32_t value;
         std::memcpy(&value, trace.rawRetval.data(), sizeof(value));
         return value;
      }
   };
}  // namespace

TEST_CASE("Node execution owns cached backends exclusively and resets each transaction")
{
   NativeService fixture;
   // The psizam engines check a compiled backend out of the cache for the
   // length of a transaction, so the cache's mappings come and go. wasmtime
   // owns its code mappings and shares one compiled module between
   // transactions, so its cache never reports any.
   const bool checkedOut = psibase::vm::selected().name != "wasmtime";
   {
      psibase::TransactionContext first{fixture.block, fixture.signedTransaction, fixture.trace,
                                        psibase::DbMode::transaction()};
      CHECK(NativeService::value(fixture.run(first)) == 8);
      CHECK(NativeService::value(fixture.called(first, fixture.service)) == 9);
      CHECK(fixture.cache.span().empty());
      {
         psibase::TransactionContext second{fixture.block, fixture.signedTransaction, fixture.trace,
                                            psibase::DbMode::transaction()};
         CHECK(NativeService::value(fixture.run(second)) == 8);
         CHECK(fixture.cache.span().empty());
      }
      CHECK(fixture.cache.span().empty() != checkedOut);
   }
   CHECK(fixture.cache.span().empty() != checkedOut);
   auto compiled = fixture.cache.span();
   {
      // Each transaction starts from fresh service state on every engine.
      psibase::TransactionContext next{fixture.block, fixture.signedTransaction, fixture.trace,
                                       psibase::DbMode::transaction()};
      CHECK(NativeService::value(fixture.run(next)) == 8);
   }
   auto reused = fixture.cache.span();
   CHECK(reused.size() == compiled.size());
   for (auto bytes : reused)
      CHECK(std::ranges::any_of(compiled,
                                [&](auto previous) { return bytes.data() == previous.data(); }));
}

TEST_CASE("Native config writes reject VM limits that cannot be instantiated")
{
   for (auto table : {psibase::transactionWasmConfigTable, psibase::proofWasmConfigTable})
   {
      NativeService fixture;
      auto mode = psibase::DbMode::transaction();
      psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                               fixture.trace, mode};
      auto action = fixture.action();
      psibase::ActionTrace trace;
      psibase::ActionContext context{transaction, action, trace};
      HostOfATest host{{
          fixture.block.db, transaction, mode,
          {.codeNum = fixture.service, .flags = psibase::CodeRow::isPrivileged}, &context}};
      auto handle = host.kvOpen(static_cast<uint32_t>(psibase::DbId::native), {},
                                static_cast<uint32_t>(psibase::KvMode::write));
      auto                   key    = psio::encode(psio::key{}, psibase::WasmConfigRow::key(table));
      psibase::WasmConfigRow valid;
      auto expected = psio::to_pssz(valid);
      // Seed the existing row through the fixture's database. The host writes
      // below must fail in validation before resource notifications execute.
      fixture.block.db.kvPut(psibase::DbId::native, valid.key(table), valid);
      for (bool pages : {true, false})
      {
         auto invalid = valid;
         if (pages)
            invalid.vmOptions.max_pages = 65537;
         else
            invalid.vmOptions.max_stack_bytes = 0xffffffffu;
         CHECK_THROWS(host.kvPut(handle, key, psio::to_pssz(invalid)));
         auto retained = fixture.block.db.kvGetRaw(psibase::DbId::native, key);
         REQUIRE(retained.has_value());
         CHECK(std::ranges::equal(*retained, expected));
      }
   }
}

// A put by a service to a table of `native` it does not write was always
// refused. A remove was not: the check looked at the code tables only, so
// a service holding a write handle to `native` could remove a row the
// node alone writes (doc/consensus/delta-set-attestation.md, section 9).
// The Rust node: a_service_removes_no_row_of_a_table_the_node_alone_writes.
TEST_CASE("A service neither puts nor removes a row of a native table the node alone writes")
{
   NativeService fixture;
   auto          mode = psibase::DbMode::transaction();
   psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction, fixture.trace,
                                            mode};
   auto                     action = fixture.action();
   psibase::ActionTrace     trace;
   psibase::ActionContext   context{transaction, action, trace};
   HostOfATest host{{
       fixture.block.db, transaction, mode,
       {.codeNum = fixture.service, .flags = psibase::CodeRow::isPrivileged}, &context}};
   auto handle = host.kvOpen(static_cast<uint32_t>(psibase::DbId::native), {},
                             static_cast<uint32_t>(psibase::KvMode::write));
   const auto refused = Catch::Matchers::ContainsSubstring("Unrecognized key in nativeConstrained");
   auto       keyOf   = [](const auto& value)
   {
      auto key = psio::to_key(value);
      return std::vector<char>(key.begin(), key.end());
   };
   auto stored = [&](const std::vector<char>& key) -> std::optional<std::vector<char>>
   {
      auto row = fixture.block.db.kvGetRaw(psibase::DbId::native, key);
      if (!row)
         return std::nullopt;
      return std::vector<char>(row->begin(), row->end());
   };

   // The two rows as the node writes them, and a row of a table `native`
   // does not have
   const psibase::AccountNumber producer{"prod"};
   psibase::DeltaCommitRow      commitRow{producer, 7, {}};
   commitRow.commit.fill(9);
   psibase::DeltaAttestRow attestRow{.changes = {{2, 2}}};
   // (block 133 writes slot 5)
   psibase::RecentBlockRow recentRow{.slot = 5};
   recentRow.blockId.fill(9);
   recentRow.blockId[0] = recentRow.blockId[1] = recentRow.blockId[2] = 0;
   recentRow.blockId[3]                                               = 133;
   struct Row
   {
      const char*       name;
      std::vector<char> key;
      std::vector<char> value;
   };
   const std::vector<Row> rows{
       {"the commit row", keyOf(psibase::deltaCommitKey(7, producer)), psio::to_pssz(commitRow)},
       {"the attest row", keyOf(psibase::deltaAttestKey()), psio::to_pssz(attestRow)},
       {"a row of the record of recent blocks", keyOf(psibase::recentBlockKey(5)),
        psio::to_pssz(recentRow)},
       {"a row of table 27", keyOf(std::tuple{std::uint16_t{27}, std::uint8_t{0}}), {'\x01'}},
   };
   for (const auto& row : rows)
   {
      INFO(row.name);
      // No row yet: a put is refused, and a remove asks nothing and
      // removes nothing
      CHECK_THROWS_WITH(host.kvPut(handle, row.key, row.value), refused);
      CHECK(!stored(row.key));
      CHECK_NOTHROW(host.kvRemove(handle, row.key));
      CHECK(!stored(row.key));
      // The node writes it. A service removes it no more than it puts
      // it, and the row is as it was.
      fixture.block.db.kvPutRaw(psibase::DbId::native, row.key, row.value);
      CHECK_THROWS_WITH(host.kvRemove(handle, row.key), refused);
      CHECK(stored(row.key) == row.value);
      auto other = row.value;
      other.back() ^= 1;
      CHECK_THROWS_WITH(host.kvPut(handle, row.key, other), refused);
      CHECK(stored(row.key) == row.value);
   }
   // A table a service writes is as it was: a row of the notify table,
   // which has no check of its own on removal, is removed
   {
      const auto key =
          keyOf(std::tuple{psibase::notifyTable, psibase::nativeTablePrimaryIndex, std::uint32_t{7}});
      const std::vector<char> value{'\x00'};
      fixture.block.db.kvPutRaw(psibase::DbId::native, key, value);
      REQUIRE(stored(key) == value);
      CHECK_NOTHROW(host.kvRemove(handle, key));
      CHECK(!stored(key));
   }
}

// The table of failed events is the node's in every `events` database, and
// the write-only database is one: the `events` database of index thread 0.
// No index service reaches the table to write: handle 0 is under its own
// account, and handle 1 only reads. A transaction does: a service that may
// open databases opens the write-only database by its number and writes
// it. Its put of a key of the table and its remove of that key are
// refused in the guard's words, and its put of the first key above the
// table is taken.
// The Rust node: a_service_cannot_write_the_table_of_failed_events.
TEST_CASE("A service cannot write the table of failed events in the write-only database")
{
   NativeService               fixture;
   auto                        mode = psibase::DbMode::transaction();
   psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction, fixture.trace,
                                           mode};
   auto                        action = fixture.action();
   psibase::ActionTrace        trace;
   psibase::ActionContext      context{transaction, action, trace};
   HostOfATest host{{fixture.block.db,
                     transaction,
                     mode,
                     {.codeNum = fixture.service, .flags = psibase::CodeRow::isPrivileged},
                     &context}};
   auto        handle = host.kvOpen(static_cast<uint32_t>(psibase::DbId::writeOnly), {},
                                    static_cast<uint32_t>(psibase::KvMode::write));
   const auto  refused =
       Catch::Matchers::ContainsSubstring("the table of failed events is written by the node only");
   auto stored = [&](const std::vector<char>& key) -> std::optional<std::vector<char>>
   {
      auto row = fixture.block.db.kvGetRaw(psibase::DbId::writeOnly, key);
      if (!row)
         return std::nullopt;
      return std::vector<char>(row->begin(), row->end());
   };
   const auto              prefix = psio::to_key(psibase::failedIndexEventPrefix());
   const std::vector<char> table(prefix.begin(), prefix.end());
   REQUIRE(table == std::vector<char>(11, '\0'));
   // A row of the table (block 7, event 0), and the first key above it
   const auto              rowKey = psio::to_key(psibase::failedIndexEventKey(7, 0));
   const std::vector<char> inTable(rowKey.begin(), rowKey.end());
   REQUIRE(std::equal(table.begin(), table.end(), inTable.begin()));
   auto above   = table;
   above.back() = 1;
   const std::vector<char> hello{'h', 'e', 'l', 'l', 'o'};

   // Above the table: the put is taken
   CHECK_NOTHROW(host.kvPut(handle, above, hello));
   CHECK(stored(above) == hello);
   // A key of the table, and the table's prefix alone: the put is refused,
   // and so is the remove
   for (const auto& key : {inTable, table})
   {
      CHECK_THROWS_WITH(host.kvPut(handle, key, hello), refused);
      CHECK(!stored(key));
      CHECK_THROWS_WITH(host.kvRemove(handle, key), refused);
   }
   // What was taken is as it was
   CHECK(stored(above) == hello);
}

// The same as the cases both nodes run say it: `serviceWrites` of
// doc/consensus/vectors/delta-attest-rules.json (the Rust node:
// a_services_writes_to_the_rows_of_attesting_are_as_the_vectors_say in
// rust/node/psinode-native/tests/native_functions.rs). For each case: the
// row before, one put or remove of a privileged service that holds a
// write handle to `native`, how it ends, and the row after. The outcomes
// are the file's, written by hand in its model; this holds the node to
// them.
TEST_CASE("A service's writes to the rows of attesting are as the vectors say",
          "[delta-attest][service-writes]")
{
   std::ifstream in(PSIBASE_DELTA_ATTEST_RULES_VECTORS, std::ios::binary);
   REQUIRE(in.good());
   const std::string   text{std::istreambuf_iterator<char>{in}, {}};
   rapidjson::Document doc;
   doc.Parse(text.data(), text.size());
   REQUIRE(!doc.HasParseError());
   REQUIRE(doc.HasMember("serviceWrites"));
   const auto& cases = doc["serviceWrites"];
   REQUIRE(cases.Size() >= 9);

   NativeService               fixture;
   auto                        mode = psibase::DbMode::transaction();
   psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction, fixture.trace,
                                           mode};
   auto                        action = fixture.action();
   psibase::ActionTrace        trace;
   psibase::ActionContext      context{transaction, action, trace};
   HostOfATest    host{{
       fixture.block.db,
       transaction,
       mode,
          {.codeNum = fixture.service, .flags = psibase::CodeRow::isPrivileged},
       &context}};
   auto handle = host.kvOpen(static_cast<uint32_t>(psibase::DbId::native), {},
                             static_cast<uint32_t>(psibase::KvMode::write));
   // (lower-case hex, or null)
   const auto unhex = [](const rapidjson::Value& v) -> std::optional<std::vector<char>>
   {
      if (!v.IsString())
         return std::nullopt;
      const auto digit = [](char c) -> unsigned { return c <= '9' ? c - '0' : c - 'a' + 10; };
      const std::string_view hex{v.GetString(), v.GetStringLength()};
      std::vector<char>      out;
      for (std::size_t i = 0; i + 1 < hex.size(); i += 2)
         out.push_back(static_cast<char>(digit(hex[i]) << 4 | digit(hex[i + 1])));
      return out;
   };
   const auto stored = [&](const std::vector<char>& key) -> std::optional<std::vector<char>>
   {
      auto row = fixture.block.db.kvGetRaw(psibase::DbId::native, key);
      if (!row)
         return std::nullopt;
      return std::vector<char>(row->begin(), row->end());
   };
   std::size_t refused = 0, nothing = 0;
   for (const auto& c : cases.GetArray())
   {
      INFO(c["name"].GetString());
      const auto key    = unhex(c["key"]);
      const auto before = unhex(c["rowBefore"]);
      REQUIRE(key.has_value());
      // The state before: the row as the node wrote it, or none
      if (before)
         fixture.block.db.kvPutRaw(psibase::DbId::native, *key, *before);
      else
         fixture.block.db.kvRemoveRaw(psibase::DbId::native, *key);
      REQUIRE(stored(*key) == before);
      // The one call
      std::optional<std::string> error;
      const std::string          op = c["op"].GetString();
      try
      {
         if (op == "put")
         {
            const auto value = unhex(c["value"]);
            REQUIRE(value.has_value());
            host.kvPut(handle, *key, *value);
         }
         else
         {
            REQUIRE(op == "remove");
            REQUIRE(c["value"].IsNull());
            host.kvRemove(handle, *key);
         }
      }
      catch (std::exception& e)
      {
         error = e.what();
      }
      const std::string outcome = c["outcome"].GetString();
      if (outcome == "refused")
      {
         ++refused;
         CHECK(error == std::optional<std::string>{c["why"].GetString()});
      }
      else
      {
         REQUIRE(outcome == "nothing");
         REQUIRE(c["why"].IsNull());
         ++nothing;
         CHECK(error == std::optional<std::string>{});
      }
      CHECK(stored(*key) == unhex(c["rowAfter"]));
   }
   // (7 refused and 2 that change nothing when this was written)
   CHECK(refused >= 7);
   CHECK(nothing >= 2);
   CHECK(refused + nothing == cases.Size());
}

// The row of the settings of index requests (native table 24,
// IndexConfigRow) is a row a privileged service writes and removes: its
// put is held to the row's write check, whose words are the Rust node's
// (verify_index_config_row in rust/node/psinode-native/src/
// native_functions.rs), and its removal is taken, after which the
// defaults hold (7, 1,000, no root service).
TEST_CASE("A service writes and removes the row of the index settings",
          "[index-config][service-writes]")
{
   NativeService               fixture;
   auto                        mode = psibase::DbMode::transaction();
   psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction, fixture.trace,
                                           mode};
   auto                        action = fixture.action();
   psibase::ActionTrace        trace;
   psibase::ActionContext      context{transaction, action, trace};
   HostOfATest    host{{
       fixture.block.db,
       transaction,
       mode,
          {.codeNum = fixture.service, .flags = psibase::CodeRow::isPrivileged},
       &context}};
   auto       handle = host.kvOpen(static_cast<uint32_t>(psibase::DbId::native), {},
                                   static_cast<uint32_t>(psibase::KvMode::write));
   const auto stored = [&](const std::vector<char>& key) -> std::optional<std::vector<char>>
   {
      auto row = fixture.block.db.kvGetRaw(psibase::DbId::native, key);
      if (!row)
         return std::nullopt;
      return std::vector<char>(row->begin(), row->end());
   };
   const auto refusal = [&](const std::vector<char>& key,
                            const std::vector<char>& value) -> std::string
   {
      try
      {
         host.kvPut(handle, key, value);
      }
      catch (std::exception& e)
      {
         return e.what();
      }
      return "";
   };
   const std::vector<char> key{0, 24, 0};
   REQUIRE(!stored(key));

   // The row with a root service named and other limits is taken
   psibase::IndexConfigRow row{.maxCannotFailEventsPerTransaction = 3,
                               .maxCannotFailEventsPerBlock       = psibase::maxBlockIndexEvents,
                               .eventRootService = psibase::AccountNumber{"merkle"}};
   const auto              packed = psio::to_pssz(row);
   CHECK(packed.size() == 16);
   CHECK(refusal(key, packed) == "");
   CHECK(stored(key) == std::optional{packed});

   // What is not the row leaves the row there as it was
   auto shorter = packed;
   shorter.resize(12);
   auto longer = packed;
   longer.push_back(0);
   CHECK(refusal(key, shorter) == "IndexConfigRow has invalid format");
   CHECK(refusal(key, longer) == "IndexConfigRow has invalid format");
   CHECK(refusal(key, {}) == "IndexConfigRow has invalid format");
   CHECK(refusal({0, 24, 0, 0}, packed) == "IndexConfigRow has incorrect key");
   CHECK(refusal({0, 24, 1}, packed) == "IndexConfigRow has incorrect key");
   row.maxCannotFailEventsPerBlock = psibase::maxBlockIndexEvents + 1;
   CHECK(refusal(key, psio::to_pssz(row)) ==
         "maxCannotFailEventsPerBlock is more than the index requests a block may hold");
   CHECK(stored(key) == std::optional{packed});
   CHECK(!stored({0, 24, 0, 0}));
   CHECK(!stored({0, 24, 1}));

   // Its removal is taken, and so is the removal of a key with no row
   CHECK_NOTHROW(host.kvRemove(handle, key));
   CHECK(!stored(key));
   CHECK_NOTHROW(host.kvRemove(handle, key));
}

// THE FURTHER CODE ENTRIES OF ACCOUNTS (gofractally/psibase#3374): native
// table 34, one row an account beside its code row, which a privileged
// service writes (`setcode`) and the node holds, at every put, to the one
// canonical form (psibase::codeEntriesRowRefusal in nativeTables.hpp).
// The same in the Rust node (verify_code_entries_row in
// rust/node/psinode-native/src/native_functions.rs), whose tests these
// two follow: a_privileged_service_writes_an_accounts_code_entries and
// a_code_entries_row_that_breaks_a_rule_is_refused_in_the_rules_own_words
// in rust/node/psinode-native/tests/native_functions.rs.
namespace
{
   // The row of an account with these entries, packed: each a kind and
   // the byte its hash is 32 of
   std::vector<char> packedCodeEntries(
       psibase::AccountNumber                                       account,
       std::initializer_list<std::pair<std::uint8_t, std::uint8_t>> entries)
   {
      psibase::CodeEntriesRow row{.account = account};
      for (const auto& [kind, byte] : entries)
      {
         psibase::CodeEntry entry{.kind = kind};
         entry.hash.fill(byte);
         row.entries.push_back(entry);
      }
      return psio::to_pssz(row);
   }
}  // namespace

// A privileged service puts, changes, reads and removes an account's row
// of code entries, and each write is counted for storage as any row a
// service writes: by the row's key and value, and by the difference when
// a row takes the place of another. A service without the privilege
// opens no handle to `native`.
TEST_CASE("A privileged service writes, reads and removes an account's code entries",
          "[code-entries][service-writes]")
{
   using psibase::storageCost;
   using psibase::StorageUsage;
   NativeService               fixture;
   auto                        mode = psibase::DbMode::transaction();
   psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction, fixture.trace,
                                           mode};
   auto                        action = fixture.action();
   psibase::ActionTrace        trace;
   psibase::ActionContext      context{transaction, action, trace};
   HostOfATest    host{{
       fixture.block.db,
       transaction,
       mode,
          {.codeNum = fixture.service, .flags = psibase::CodeRow::isPrivileged},
       &context}};
   // (a handle the service reads through too: a put through it answers
   // with the size of the row that was there, -1 for none)
   auto handle = host.kvOpen(static_cast<uint32_t>(psibase::DbId::native), {},
                             static_cast<uint32_t>(psibase::KvMode::readWrite));
   const auto keyOf = [](const auto& value)
   {
      auto key = psio::to_key(value);
      return std::vector<char>(key.begin(), key.end());
   };
   const auto stored = [&](const std::vector<char>& key) -> std::optional<std::vector<char>>
   {
      auto row = fixture.block.db.kvGetRaw(psibase::DbId::native, key);
      if (!row)
         return std::nullopt;
      return std::vector<char>(row->begin(), row->end());
   };
   // What the service reads under a key: the row, into a destination
   // with room to spare, or none
   const auto readBack = [&](const std::vector<char>& key) -> std::optional<std::vector<char>>
   {
      const std::uint32_t room = 256;
      host.begin();
      const auto keyAt = host.place(key);
      const auto at    = host.place(std::vector<char>(room));
      const auto full  = host.kvGet(handle, keyAt, HostOfATest::size(key), at,
                                    static_cast<std::int32_t>(room), 0);
      if (full < 0)
         return std::nullopt;
      REQUIRE(full <= room);
      return std::vector<char>(host.memory.begin() + at, host.memory.begin() + at + full);
   };
   const auto refusal = [&](const std::vector<char>& key, const std::vector<char>& value,
                            std::uint32_t flags = 0) -> std::string
   {
      try
      {
         host.kvPut(handle, key, value, flags);
      }
      catch (std::exception& e)
      {
         return e.what();
      }
      return "";
   };
   // What the transaction has counted since this was last asked
   auto       counted = transaction.storageUsage;
   const auto since   = [&]
   {
      const auto         now = transaction.storageUsage;
      const StorageUsage result{now.objectiveAdded - counted.objectiveAdded,
                                now.objectiveRemoved - counted.objectiveRemoved,
                                now.writeOnlyAdded - counted.writeOnlyAdded,
                                now.writeOnlyRemoved - counted.writeOnlyRemoved};
      counted = now;
      return result;
   };

   const psibase::AccountNumber alice{"alice"};
   const psibase::AccountNumber bob{"bob"};
   const auto                   key = keyOf(psibase::codeEntriesKey(alice));
   CHECK(key == std::vector<char>{0, 34, 0, 0x09, 0x17, '\x8f', 0, 0, 0, 0, 0});
   // (kind 1: the folder of the account's pages)
   const auto one = packedCodeEntries(alice, {{1, 0xab}});
   const auto two = packedCodeEntries(alice, {{1, 0xab}, {2, 0xcd}});
   CHECK(one.size() == 54);
   CHECK(two.size() == 92);
   // No account has a row
   REQUIRE(!stored(key));
   CHECK(!readBack(key));

   // A new row: its key and its value
   CHECK(host.kvPut(handle, key, one) == -1);
   CHECK(stored(key) == std::optional{one});
   CHECK(readBack(key) == std::optional{one});
   CHECK(since() == StorageUsage{storageCost(11, 54), 0, 0, 0});
   // One entry more: the difference
   CHECK(host.kvPut(handle, key, two) == 54);
   CHECK(stored(key) == std::optional{two});
   CHECK(readBack(key) == std::optional{two});
   CHECK(since() == StorageUsage{storageCost(11, 92) - storageCost(11, 54), 0, 0, 0});
   // Another hash under a kind: the row is as long as it was
   const auto other = packedCodeEntries(alice, {{1, 0xef}, {2, 0xcd}});
   CHECK(host.kvPut(handle, key, other) == 92);
   CHECK(stored(key) == std::optional{other});
   CHECK(since() == StorageUsage{0, 0, 0, 0});
   // A put that is not to be written (flag 1: only where there is no row)
   // is held to the same check and writes nothing; one that breaks no
   // rule answers with the size of the row there
   CHECK(refusal(key, packedCodeEntries(alice, {{2, 0xab}, {1, 0xcd}}), 1) ==
         "CodeEntriesRow's kinds do not strictly rise");
   CHECK(host.kvPut(handle, key, one, 1) == 92);
   CHECK(stored(key) == std::optional{other});
   // A row that breaks a rule is not written over the row, and nothing
   // is counted: what was there stays
   auto longer = two;
   longer.push_back(0);
   CHECK(refusal(key, longer) == "CodeEntriesRow has invalid format");
   CHECK(refusal(key, {}) == "CodeEntriesRow has invalid format");
   CHECK(refusal(key, packedCodeEntries(bob, {{1, 0xab}})) == "CodeEntriesRow has incorrect key");
   CHECK(refusal(key, packedCodeEntries(alice, {})) ==
         "CodeEntriesRow has no entry: an account with no entry has no row");
   CHECK(stored(key) == std::optional{other});
   CHECK(since() == StorageUsage{0, 0, 0, 0});
   // One entry fewer: the difference, as removed
   CHECK(host.kvPut(handle, key, one) == 92);
   CHECK(stored(key) == std::optional{one});
   CHECK(since() == StorageUsage{0, storageCost(11, 92) - storageCost(11, 54), 0, 0});
   // Another account's row is another row
   const auto bobsKey = keyOf(psibase::codeEntriesKey(bob));
   const auto bobs    = packedCodeEntries(bob, {{7, 1}});
   CHECK(host.kvPut(handle, bobsKey, bobs) == -1);
   CHECK(stored(bobsKey) == std::optional{bobs});
   CHECK(readBack(bobsKey) == std::optional{bobs});
   CHECK(stored(key) == std::optional{one});
   CHECK(since() == StorageUsage{storageCost(11, 54), 0, 0, 0});
   // The row removed: an account with no entry has no row
   CHECK_NOTHROW(host.kvRemove(handle, key));
   CHECK(!stored(key));
   CHECK(!readBack(key));
   CHECK(since() == StorageUsage{0, storageCost(11, 54), 0, 0});
   CHECK(stored(bobsKey) == std::optional{bobs});
   // (the removal of a key with no row asks nothing and counts nothing)
   CHECK_NOTHROW(host.kvRemove(handle, key));
   CHECK(since() == StorageUsage{0, 0, 0, 0});

   // A service without the privilege opens no handle to `native`: it
   // neither puts a row nor removes one
   HostOfATest plain{{fixture.block.db,
                      transaction,
                      mode,
                      {.codeNum = fixture.service, .flags = 0},
                      &context}};
   for (auto wanted : {psibase::KvMode::read, psibase::KvMode::write, psibase::KvMode::readWrite})
   {
      CHECK_THROWS_WITH(plain.kvOpen(static_cast<uint32_t>(psibase::DbId::native), {},
                                     static_cast<uint32_t>(wanted)),
                        Catch::Matchers::Equals("service may not open databases"));
   }
   CHECK(stored(bobsKey) == std::optional{bobs});
}

// Every put of a row of table 34 is held to the canonical form, whoever
// makes it: a row that breaks a rule is refused in that rule's own words
// (the library's, psibase::NotCodeEntries) with the node's cause for an
// argument, and leaves what was there. The rows are those of
// doc/consensus/vectors/code-entries.json, each as a service's put: where
// its key has no row, and then over a row.
TEST_CASE("A code entries row a service puts is taken or refused as the vectors say",
          "[code-entries][service-writes]")
{
   std::ifstream in(PSIBASE_CODE_ENTRIES_VECTORS, std::ios::binary);
   REQUIRE(in.good());
   const std::string   text{std::istreambuf_iterator<char>{in}, {}};
   rapidjson::Document file;
   file.Parse(text.data(), text.size());
   REQUIRE(!file.HasParseError());
   REQUIRE(file.HasMember("rows"));
   REQUIRE(file["rows"].Size() >= 55);
   // THE CAUSE of each refusal is the node's cause for an argument (8,
   // `causes` of host-api.json; the vector file states it), never the
   // service's own abort (0)
   REQUIRE(file["put"]["cause"].GetUint() == 8);
   REQUIRE(static_cast<std::uint32_t>(psibase::Cause::argument) == 8);

   NativeService               fixture;
   auto                        mode = psibase::DbMode::transaction();
   psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction, fixture.trace,
                                           mode};
   auto                        action = fixture.action();
   psibase::ActionTrace        trace;
   psibase::ActionContext      context{transaction, action, trace};
   HostOfATest    host{{
       fixture.block.db,
       transaction,
       mode,
          {.codeNum = fixture.service, .flags = psibase::CodeRow::isPrivileged},
       &context}};
   auto handle = host.kvOpen(static_cast<uint32_t>(psibase::DbId::native), {},
                             static_cast<uint32_t>(psibase::KvMode::write));
   // (lower-case hex)
   const auto unhex = [](const rapidjson::Value& v)
   {
      REQUIRE(v.IsString());
      const auto digit = [](char c) -> unsigned { return c <= '9' ? c - '0' : c - 'a' + 10; };
      const std::string_view hex{v.GetString(), v.GetStringLength()};
      std::vector<char>      out;
      for (std::size_t i = 0; i + 1 < hex.size(); i += 2)
         out.push_back(static_cast<char>(digit(hex[i]) << 4 | digit(hex[i + 1])));
      return out;
   };
   const auto stored = [&](const std::vector<char>& key) -> std::optional<std::vector<char>>
   {
      auto row = fixture.block.db.kvGetRaw(psibase::DbId::native, key);
      if (!row)
         return std::nullopt;
      return std::vector<char>(row->begin(), row->end());
   };
   // What a put ends with: nothing, or the words and the node's cause
   // (none: the failure is not the node's)
   struct Refusal
   {
      std::string                   text;
      std::optional<psibase::Cause> cause;
   };
   const auto put = [&](const std::vector<char>& key,
                        const std::vector<char>& value) -> std::optional<Refusal>
   {
      try
      {
         host.kvPut(handle, key, value);
      }
      catch (const psibase::Failure& failure)
      {
         return Refusal{failure.what(), failure.cause};
      }
      catch (const std::exception& e)
      {
         return Refusal{e.what(), std::nullopt};
      }
      return std::nullopt;
   };
   // The table is the key's first two bytes, and every key of table 34
   // reaches this check whatever follows them (another index, a longer
   // key). A key that is not of table 34 does not: such a put ends with
   // another table's refusal, and the case is the library's alone.
   const auto ofTheTable = [](const std::vector<char>& key)
   { return key.size() >= 2 && key[0] == 0 && key[1] == 34; };

   // Where the key has no row: taken and stored as it is, or refused in
   // the file's words with that cause, nothing stored
   std::size_t           taken = 0, refused = 0, elsewhere = 0;
   std::set<std::string> words;
   for (const auto& c : file["rows"].GetArray())
   {
      INFO(c["name"].GetString());
      const auto        key     = unhex(c["key"]);
      const auto        value   = unhex(c["value"]);
      const std::string outcome = c["outcome"].GetString();
      const auto        error   = put(key, value);
      if (!ofTheTable(key))
      {
         REQUIRE(error.has_value());
         REQUIRE(c.HasMember("why"));
         CHECK(error->text != c["why"].GetString());
         ++elsewhere;
         continue;
      }
      if (outcome == "accepted")
      {
         CHECK(!error);
         CHECK(stored(key) == std::optional{value});
         CHECK_NOTHROW(host.kvRemove(handle, key));
         ++taken;
      }
      else
      {
         REQUIRE(outcome == "refused");
         REQUIRE(error.has_value());
         CHECK(error->text == c["why"].GetString());
         CHECK(error->cause == std::optional{psibase::Cause::argument});
         words.insert(error->text);
         ++refused;
      }
      CHECK(!stored(key));
   }
   // (a case for each rule; 9 rows taken, 43 refused and 3 under keys of
   // no row of this table when this was written)
   CHECK(words.size() == 7);
   CHECK(taken >= 9);
   CHECK(refused >= 43);
   CHECK(elsewhere == 3);

   // Where the account has a row: a refused put leaves it as it was, and
   // leaves no row under a key of its own
   const psibase::AccountNumber alice{"alice"};
   const auto                   aliceKey = psio::to_key(psibase::codeEntriesKey(alice));
   const std::vector<char>      there(aliceKey.begin(), aliceKey.end());
   const auto                   good = packedCodeEntries(alice, {{1, 0xab}, {2, 0xcd}});
   CHECK(!put(there, good));
   REQUIRE(stored(there) == std::optional{good});
   std::size_t over = 0, wider = 0;
   for (const auto& c : file["rows"].GetArray())
   {
      INFO(c["name"].GetString() << ", over a row");
      const auto key = unhex(c["key"]);
      if (!ofTheTable(key) || std::string{c["outcome"].GetString()} != "refused")
         continue;
      const auto error = put(key, unhex(c["value"]));
      REQUIRE(error.has_value());
      CHECK(error->text == c["why"].GetString());
      CHECK(error->cause == std::optional{psibase::Cause::argument});
      CHECK(stored(there) == std::optional{good});
      if (key != there)
      {
         CHECK(!stored(key));
      }
      else
         ++over;
      // (a row with a member this node does not know: refused for its
      // format, as any bytes that are not exactly a packed row)
      if (c.HasMember("skipping"))
      {
         CHECK(key == there);
         CHECK(error->text == "CodeEntriesRow has invalid format");
         ++wider;
      }
   }
   // (29 of the refused rows are under that account's key)
   CHECK(over >= 29);
   CHECK(wider >= 4);
   // Only the rows were at fault: the row's removal is taken
   CHECK_NOTHROW(host.kvRemove(handle, there));
   CHECK(!stored(there));
}

// A service's ordinary write does not check what a row declares
// (psio::to_pssz is the fast write, gofractally/psio#14): the node is the
// reader that validates a row it will itself read. HostConfigRow declares its
// two strings UTF-8.
TEST_CASE("Native rows written by a service are validated against their declaration")
{
   NativeService fixture;
   auto          mode = psibase::DbMode::rpc();
   psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction, fixture.trace,
                                            mode};
   auto                   action = fixture.action();
   psibase::ActionTrace   trace;
   psibase::ActionContext context{transaction, action, trace};
   HostOfATest host{{fixture.block.db, transaction, mode,
                                 {.codeNum = fixture.service,
                                  .flags   = psibase::CodeRow::isPrivileged |
                                             psibase::ExecutionContext::isLocal},
                                 &context}};
   auto handle = host.kvOpen(static_cast<uint32_t>(psibase::HostConfigRow::db), {},
                             static_cast<uint32_t>(psibase::KvMode::write));
   auto key    = psio::to_key(psibase::hostConfigKey());

   psibase::HostConfigRow row{.hostVersion = "1.0", .config = "{}"};
   psibase::HostConfigRow bad = row;
   bad.config                 = "{\"name\":\"\xff\"}";
   // The service's write packs both; only a validating reader tells them apart.
   const auto good   = psio::to_pssz(row);
   const auto spoilt = psio::to_pssz(bad);
   REQUIRE(psio::validate_pssz<psibase::HostConfigRow>(good).ok());
   REQUIRE(!psio::validate_pssz<psibase::HostConfigRow>(spoilt).ok());

   fixture.block.db.checkoutSubjective();
   CHECK_THROWS_WITH(host.kvPut(handle, key, spoilt),
                     Catch::Matchers::ContainsSubstring("HostConfigRow has invalid format"));
   CHECK_NOTHROW(host.kvPut(handle, key, good));
   fixture.block.db.abortSubjective();
}

TEST_CASE("Node host bounds traps and watchdog timeouts leave cached code reusable")
{
   NativeService fixture;
   for (auto sender : {1u, 3u, 2u})
   {
      {
         psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                                 fixture.trace, psibase::DbMode::transaction()};
         if (sender == 2)
         {
            transaction.setWatchdog(std::chrono::milliseconds(20));
            CHECK_THROWS_AS(fixture.run(transaction, sender), psibase::TimeoutException);
         }
         else
            CHECK_THROWS(fixture.run(transaction, sender));
      }
      CHECK_FALSE(psizam::detail::timed_run_has_timed_out.load());
      {
         psibase::TransactionContext next{fixture.block, fixture.signedTransaction, fixture.trace,
                                          psibase::DbMode::transaction()};
         CHECK(NativeService::value(fixture.run(next)) == 8);
      }
      CHECK_FALSE(psizam::detail::timed_run_has_timed_out.load());
   }
}

TEST_CASE("A span of no bytes is checked where it starts in a 16-bit memory only")
{
   NativeService fixture;
   // A module of psizam's memory16 profile, and the ordinary module that is
   // left when the custom section saying so is taken off its end.
   const auto small = psizam::read_wasm(PSIBASE_PSIZAM_MEMORY16_SERVICE_WASM);
   auto       plain = small;
   {
      const std::string_view name = "psizam.execution";
      auto at = std::search(plain.begin(), plain.end(), name.begin(), name.end());
      REQUIRE(at != plain.end());
      // (a custom section: its number 0, its size, the length of its name)
      REQUIRE(at - plain.begin() >= 3);
      REQUIRE(at[-3] == 0);
      REQUIRE(at[-1] == name.size());
      REQUIRE(at - 1 + at[-2] == plain.end());
      plain.erase(at - 3, plain.end());
   }
   const psibase::AccountNumber smallService{"vm-small"};
   const psibase::AccountNumber plainService{"vm-plain"};
   REQUIRE(smallService.str() == "vm-small");
   REQUIRE(plainService.str() == "vm-plain");
   for (const auto& [account, code] : {std::pair{smallService, &small}, {plainService, &plain}})
   {
      psibase::CodeRow row{.codeNum = account};
      fixture.block.db.kvPut(row.db, row.key(), row);
      const auto stated = psibase::compressCode(
          {reinterpret_cast<const char*>(code->data()), code->size()}, true);
      psibase::setCode(fixture.block.db, account, 0, 0, stated.inflatedSize, stated.code);
   }
   // What the service is told when it hands setRetval `length` bytes at
   // `start`: how many were taken, or the cause and the text of the failure.
   auto span = [&](psibase::AccountNumber account, std::uint32_t start, std::uint32_t length)
   {
      psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                              fixture.trace, psibase::DbMode::transaction()};
      psibase::Action             request{
          .sender  = psibase::AccountNumber{std::uint64_t{length} << 32 | start},
          .service = account};
      psibase::ActionTrace        result;
      try
      {
         transaction.execNonTrxAction(0, request, result);
         return "took " + std::to_string(result.rawRetval.size());
      }
      catch (const std::exception& e)
      {
         const auto cause = psibase::causeInFlight();
         return (cause ? "cause " + std::to_string(static_cast<std::uint32_t>(*cause))
                       : std::string("no cause")) +
                ": " + e.what();
      }
   };
   const std::string outside = "cause 8: host span is outside linear memory";
   // The memory is one page in both. Bytes are checked alike in both.
   for (auto account : {smallService, plainService})
   {
      INFO(account.str());
      CHECK(span(account, 0, 0) == "took 0");
      CHECK(span(account, 65535, 1) == "took 1");
      CHECK(span(account, 65536, 0) == "took 0");
      CHECK(span(account, 65536, 1) == outside);
      CHECK(span(account, 65537, 1) == outside);
      CHECK(span(account, 0xffffffffu, 1) == outside);
   }
   // No bytes that start past the end: an ordinary memory is not looked at,
   // a 16-bit one refuses them. It is psizam's rule for a span
   // (wasmtime_backend.hpp, value_traits<std::span>::load) and the Rust
   // engine's (check_span); the node's own engines and the Rust node agree.
   for (std::uint32_t start : {65537u, 0x80000000u, 0xffffffffu})
   {
      INFO(start);
      CHECK(span(smallService, start, 0) == outside);
      CHECK(span(plainService, start, 0) == "took 0");
   }
}

namespace
{
   // Existing preverification token envelope; this test exercises admission
   // against changed proof bytes and a verifier that must not execute on a hit.
   struct PreverifiedToken
   {
      bool                 success;
      psibase::RunMode     mode;
      psibase::Action      action;
      psibase::Checksum256 context;
      PSIO_REFLECT(PreverifiedToken, success, mode, action, context)
   };
}  // namespace

TEST_CASE("Preverified proof tokens skip only the matching verification request")
{
   NativeService fixture;
   fixture.block.active = true;
   psibase::Transaction unsignedTransaction;
   // (the claim names the fixture's code by its hash)
   const auto held = fixture.block.db.kvGet<psibase::CodeRow>(psibase::CodeRow::db,
                                                              psibase::codeKey(fixture.service));
   REQUIRE(held.has_value());
   unsignedTransaction.claims.push_back({.verifier = held->codeHash});
   psibase::SignedTransaction transaction{
       psio::shared_pssz<psibase::Transaction>{unsignedTransaction},
       {{'p', 'r', 'o', 'o', 'f'}}};
   auto id     = psibase::sha256(transaction.transaction.data(), transaction.transaction.size());
   // The transaction names slot 0 of the record of recent blocks. What
   // its verify code is handed is the hash over the tag, that block's
   // whole id and the transaction's id (doc/consensus/claims-build.md,
   // 2.3), written out here byte by byte.
   psibase::RecentBlockRow named{.slot = 0};
   named.blockId.fill(0x5a);
   named.blockId[0] = named.blockId[1] = named.blockId[2] = 0;
   named.blockId[3]                                       = 128;
   fixture.block.db.kvPut(named.db, named.key(), named);
   auto handedFor = [&](const psibase::Checksum256& blockId)
   {
      std::string bytes = "psibase:transaction:v1";
      bytes.append(reinterpret_cast<const char*>(blockId.data()), blockId.size());
      bytes.append(reinterpret_cast<const char*>(id.data()), id.size());
      REQUIRE(bytes.size() == 86);
      return psibase::sha256(bytes.data(), bytes.size());
   };
   auto tokenFor = [&](const psibase::Checksum256& handed)
   {
      return psibase::sha256(
          PreverifiedToken{true, psibase::RunMode::verify,
                           psibase::makeVerifyByHash(transaction, handed, 0),
                           fixture.block.getVerifyContextId()});
   };
   auto token = tokenFor(handedFor(named.blockId));
   psibase::TransactionTrace accepted;
   // The fixture is deliberately not marked as a verifier. A valid token must
   // skip execution; any request miss must fail the normal verifier admission.
   CHECK_NOTHROW(fixture.block.verifyProof(transaction, accepted, 0, std::chrono::milliseconds(200),
                                           nullptr, token));
   CHECK(accepted.actionTraces.empty());
   auto invalid = token;
   invalid[0] ^= 1;
   psibase::TransactionTrace rejected;
   CHECK_THROWS(fixture.block.verifyProof(transaction, rejected, 0, std::chrono::milliseconds(200),
                                          nullptr, invalid));
   CHECK(rejected.error.has_value());
   // A token for the transaction's id alone, which was what the verify
   // code was handed before, matches nothing now
   {
      psibase::TransactionTrace trace;
      CHECK_THROWS(fixture.block.verifyProof(transaction, trace, 0, std::chrono::milliseconds(200),
                                             nullptr, tokenFor(id)));
      CHECK(trace.error.has_value());
   }
   // The slot holds another block whose id ends with the same 4 bytes
   // (all a transaction named of its block before): the token for the
   // first block is no token for it, and the one for this block is.
   {
      auto other = named;
      other.blockId[4] ^= 1;
      REQUIRE(std::equal(other.blockId.end() - 4, other.blockId.end(), named.blockId.end() - 4));
      fixture.block.db.kvPut(other.db, other.key(), other);
      psibase::TransactionTrace trace;
      CHECK_THROWS(fixture.block.verifyProof(transaction, trace, 0, std::chrono::milliseconds(200),
                                             nullptr, token));
      CHECK(trace.error.has_value());
      psibase::TransactionTrace taken;
      CHECK_NOTHROW(fixture.block.verifyProof(transaction, taken, 0,
                                              std::chrono::milliseconds(200), nullptr,
                                              tokenFor(handedFor(other.blockId))));
      CHECK(taken.actionTraces.empty());
      fixture.block.db.kvPut(named.db, named.key(), named);
   }
   // A transaction that names a slot never written is refused before any
   // token is looked at, with the text both nodes have
   {
      auto elsewhere                = unsignedTransaction;
      elsewhere.tapos.refBlockIndex = 7;
      psibase::SignedTransaction naming{psio::shared_pssz<psibase::Transaction>{elsewhere},
                                        {{'p', 'r', 'o', 'o', 'f'}}};
      psibase::TransactionTrace  trace;
      CHECK_THROWS_WITH(fixture.block.verifyProof(naming, trace, 0, std::chrono::milliseconds(200),
                                                  nullptr, token),
                        Catch::Matchers::Equals(
                            "the transaction names a block this chain does not hold"));
      CHECK(trace.error ==
            std::optional<std::string>{"the transaction names a block this chain does not hold"});
      // The other way a transaction's claim is checked
      // (TransactionContext::execVerifyProof) refuses it the same
      psibase::TransactionTrace   other;
      psibase::TransactionContext context{fixture.block, naming, other,
                                          psibase::DbMode::verify()};
      CHECK_THROWS_WITH(context.execVerifyProof(0),
                        Catch::Matchers::Equals(
                            "the transaction names a block this chain does not hold"));
   }
   transaction.proofs[0].push_back('!');
   psibase::TransactionTrace changed;
   CHECK_THROWS(fixture.block.verifyProof(transaction, changed, 0, std::chrono::milliseconds(200),
                                          nullptr, token));
   CHECK(changed.error.has_value());
   CHECK_FALSE(psizam::detail::timed_run_has_timed_out.load());
}

TEST_CASE("Native cross-service calls preserve caller state stack and host span results")
{
   NativeService               fixture;
   psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction, fixture.trace,
                                           psibase::DbMode::transaction()};
   auto                        result = fixture.run(transaction, 4);
   CHECK(NativeService::value(result) == 8);
   REQUIRE(result.innerTraces.size() == 1);
   auto& inner = std::get<psibase::ActionTrace>(result.innerTraces.front().inner);
   CHECK(inner.action.sender == fixture.service);
   CHECK(inner.action.service == fixture.peer);
   CHECK(NativeService::value(inner) == 8);
   CHECK(transaction.remainingStack == transaction.getWasmConfig().vmOptions.max_stack_bytes);
   // Calling the peer used its separate memory/global state, then restored the
   // outer host action context and result transport before returning to WASM.
   CHECK(NativeService::value(fixture.called(transaction, fixture.service)) == 8);
   CHECK(NativeService::value(fixture.called(transaction, fixture.peer)) == 9);
}

TEST_CASE("Alt context deadlines and errors preserve transaction and cache ownership",
          "[.alt-timeout-probe]")
{
   for (auto sender : {5u, 6u})
   {
      std::fprintf(stderr, "Checking tight alt loop %u\n", sender);
      NativeService fixture;
      {
         psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                                 fixture.trace, psibase::DbMode::transaction()};
         transaction.setWatchdog(std::chrono::milliseconds(20));
         CHECK_THROWS_AS(fixture.run(transaction, sender), psibase::TimeoutException);
         CHECK_THROWS_AS(fixture.called(transaction, fixture.service), psibase::TimeoutException);
      }
      CHECK_FALSE(psizam::detail::timed_run_has_timed_out.load());
      {
         psibase::TransactionContext next{fixture.block, fixture.signedTransaction, fixture.trace,
                                          psibase::DbMode::transaction()};
         CHECK(NativeService::value(fixture.run(next)) == 8);
         CHECK(NativeService::value(fixture.called(next, fixture.peer)) == 8);
      }
   }
   for (auto sender : {8u, 9u})
   {
      std::fprintf(stderr, "Checking thrown alt host call %u\n", sender);
      NativeService fixture;
      {
         psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                                 fixture.trace, psibase::DbMode::transaction()};
         CHECK_THROWS_WITH(fixture.run(transaction, sender),
                           Catch::Matchers::ContainsSubstring("alt fixture failure"));
         CHECK(transaction.remainingStack == transaction.getWasmConfig().vmOptions.max_stack_bytes);
         // An execution in which a caller was told of an abort never
         // succeeds: whatever is entered in it again is refused at its first
         // host call. (The next execution is not: below.)
         CHECK_THROWS_WITH(fixture.called(transaction, fixture.service),
                           Catch::Matchers::ContainsSubstring(
                               "a service went on after it was told of an abort"));
         CHECK(transaction.remainingStack == transaction.getWasmConfig().vmOptions.max_stack_bytes);
         CHECK(fixture.cache.span().empty());
      }
      {
         psibase::TransactionContext next{fixture.block, fixture.signedTransaction, fixture.trace,
                                          psibase::DbMode::transaction()};
         CHECK(NativeService::value(fixture.run(next)) == 8);
      }
   }
   for (unsigned attempt = 0; attempt < 8; ++attempt)
   {
      std::fprintf(stderr, "Checking replay alt clear race %u\n", attempt);
      NativeService fixture;
      fixture.block.isProducing = false;
      fixture.signedTransaction.subjectiveData.emplace(100000, std::vector<char>{});
      {
         psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                                 fixture.trace, psibase::DbMode::transaction()};
         transaction.setWatchdog(std::chrono::milliseconds(2));
         CHECK_THROWS_AS(fixture.run(transaction, 10), psibase::TimeoutException);
      }
      CHECK_FALSE(psizam::detail::timed_run_has_timed_out.load());
      {
         psibase::TransactionContext next{fixture.block, fixture.signedTransaction, fixture.trace,
                                          psibase::DbMode::transaction()};
         CHECK(NativeService::value(fixture.run(next)) == 8);
      }
   }
}

// What a transaction's context knows of aborts is PUT BACK, not cleared,
// when the node's own run of a call in the callback mode is over, on a node
// that applies a block (gofractally/psibase#3326; the guard AbortMarksAside
// in TransactionContext.cpp). The cases of CallbackAbortMarksTests.cpp
// cannot tell the two apart: wherever a transaction can make such a call
// the four have their first values (its caller is not aborting, and
// callService in NativeFunctions.cpp clears serviceAbort before the call).
// So they are set by hand here, to values no transaction has at that
// point, and the call is entered as callService enters it.
TEST_CASE("A dropped callback run puts back what the transaction knew of aborts")
{
   NativeService fixture;
   fixture.block.isProducing = false;
   // What the block recorded for the two calls below
   fixture.signedTransaction.subjectiveData.emplace(2, std::vector<char>(2, 'k'));
   psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction, fixture.trace,
                                           psibase::DbMode::transaction()};
   // (an execution gives the context its limits and its stack)
   CHECK(NativeService::value(fixture.run(transaction)) == 8);
   // The peer aborts for sender 7, with "alt fixture failure": the node's
   // own run of the call fails, the failure is dropped, and the call is
   // answered what the block recorded
   auto dropped = [&]
   {
      auto request    = fixture.action(7);
      request.service = fixture.peer;
      psibase::ActionTrace result;
      transaction.execCalledAction(0, request, result, psibase::CallFlags::runModeCallback);
      CHECK(result.error == std::optional<std::string>{"alt fixture failure"});
      CHECK(result.rawRetval == std::vector<char>(2, 'k'));
   };

   const std::vector<char> told(4, 't');
   transaction.serviceAbort = true;
   transaction.abortError   = told;
   transaction.aborting     = true;
   transaction.firstAbort   = "first";
   dropped();
   CHECK(transaction.serviceAbort);
   CHECK(transaction.abortError == told);
   CHECK(transaction.aborting);
   CHECK(transaction.firstAbort == std::optional<std::string>{"first"});

   // And with none of the four set, none is set afterwards: what the run
   // left of its own abort is not the transaction's
   transaction.serviceAbort = false;
   transaction.abortError.clear();
   transaction.aborting = false;
   transaction.firstAbort.reset();
   dropped();
   CHECK_FALSE(transaction.serviceAbort);
   CHECK(transaction.abortError.empty());
   CHECK_FALSE(transaction.aborting);
   CHECK_FALSE(transaction.firstAbort.has_value());
}

TEST_CASE("A block being produced takes transactions up to the chain's size limit")
{
   NativeService fixture;
   auto&         block = fixture.block;
   auto          sized = [](std::size_t bytes, std::size_t proofBytes = 0)
   {
      psibase::Transaction transaction;
      transaction.actions.push_back(psibase::Action{.rawData = std::vector<char>(bytes)});
      psibase::SignedTransaction result;
      result.transaction = psio::shared_pssz<psibase::Transaction>{transaction};
      if (proofBytes)
         result.proofs.push_back(std::vector<char>(proofBytes));
      return result;
   };
   // A transaction counts for its packed size plus its proofs.
   const auto small = sized(100);
   const auto base  = psibase::BlockContext::blockBytes(small);
   CHECK(base >= 100);
   CHECK(psibase::BlockContext::blockBytes(sized(100, 40)) == base + 40);
   auto withSubjective           = sized(100);
   withSubjective.subjectiveData = {std::vector<char>(5000)};
   CHECK(psibase::BlockContext::blockBytes(withSubjective) == base);

   block.maxBlockSize     = 1000;
   block.transactionBytes = 0;
   block.current.transactions.clear();
   // The first transaction always fits, however large.
   CHECK(block.fits(sized(100000)));
   // After that, only what stays within the limit.
   block.current.transactions.push_back(small.transaction);
   block.transactionBytes = base;
   CHECK(block.fits(sized(100)));
   CHECK(block.fits(sized(1000 - 2 * base + 100)));
   CHECK_FALSE(block.fits(sized(1000 - 2 * base + 101)));
   CHECK_FALSE(block.fits(sized(100000)));
   // Exactly full takes nothing more.
   block.transactionBytes = 1000;
   CHECK_FALSE(block.fits(sized(0)));

   // What a validator requires of a block it receives.
   auto received = [&](std::size_t count, std::uint64_t bytes, bool genesis)
   {
      block.isGenesisBlock = genesis;
      block.current.transactions.assign(count, small.transaction);
      block.transactionBytes = bytes;
      block.checkBlockSize();
   };
   CHECK_NOTHROW(received(0, 0, false));
   CHECK_NOTHROW(received(5, 1000, false));
   CHECK_THROWS_WITH(received(5, 1001, false), "block exceeds maxBlockSize");
   CHECK_THROWS_WITH(received(2, 100000, false), "block exceeds maxBlockSize");
   // One transaction is allowed whatever its size, and so is the genesis block.
   CHECK_NOTHROW(received(1, 100000, false));
   CHECK_NOTHROW(received(40, 100000, true));
}

namespace
{
   // A privileged service's native writes, without a wasm service to make
   // them: the same host function, in the same transaction context. The
   // fixture's service is installed as the transaction service too.
   struct CodeWriter
   {
      NativeService&              fixture;
      psibase::DbMode             mode;
      psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                              fixture.trace, mode};
      psibase::Action             action = fixture.action();
      psibase::ActionTrace        trace;
      psibase::ActionContext      context{transaction, action, trace};
      HostOfATest    host{{
          fixture.block.db,
          transaction,
          mode,
          {.codeNum = fixture.service,
           .flags   = psibase::CodeRow::isPrivileged |
                      (mode.isSubjective ? psibase::ExecutionContext::isLocal : 0)},
          &context}};
      // What the cache had done once this writer was ready.
      psibase::WasmCacheStats before;

      explicit CodeWriter(NativeService&  fixture,
                          psibase::DbMode mode = psibase::DbMode::transaction())
          : fixture(fixture), mode(mode)
      {
         auto& db = fixture.block.db;
         auto  transact =
             db.kvGet<psibase::CodeRow>(psibase::CodeRow::db, psibase::codeKey(fixture.service))
                 .value();
         transact.codeNum = psibase::transactionServiceNum;
         db.kvPut(transact.db, transact.key(), transact);
         // Running the service gives the transaction its limits and the
         // host the execution context a write reports through.
         fixture.run(transaction);
         host.currentExecContext = &transaction.getExecutionContext(fixture.service);
         before                  = fixture.cache.stats();
      }
      std::uint64_t compiled() const { return fixture.cache.stats().compiled - before.compiled; }
      std::uint64_t loaded() const { return fixture.cache.stats().loaded - before.loaded; }

      static psibase::CodeByHashRow row(const std::vector<std::uint8_t>& code)
      {
         // (the code as it is stored: the module in a stream)
         return psibase::codeRowOfModule(code, 0, 0);
      }
      void put(psibase::DbId db, const psibase::CodeByHashRow& value)
      {
         // Node-local state is written inside a subjective checkout.
         auto& database = fixture.block.db;
         bool  open     = mode.isSubjective;
         if (open)
            database.checkoutSubjective();
         auto abort  = psibase::finally{[&]
                                        {
                                          if (open)
                                             database.abortSubjective();
                                        }};
         auto handle = host.kvOpen(static_cast<uint32_t>(db), {},
                                   static_cast<uint32_t>(psibase::KvMode::write));
         host.kvPut(handle, psio::encode(psio::key{}, value.key()), psio::to_pssz(value));
         if (open)
         {
            open = false;
            REQUIRE(database.commitSubjective(*fixture.system.sockets, transaction.ownedSockets));
         }
      }
      void put(psibase::DbId db, const std::vector<std::uint8_t>& code) { put(db, row(code)); }
      // Any row, as a service writes it
      void putRaw(psibase::DbId db, std::span<const char> key, std::span<const char> value)
      {
         auto handle = host.kvOpen(static_cast<uint32_t>(db), {},
                                   static_cast<uint32_t>(psibase::KvMode::write));
         host.kvPut(handle, key, value);
      }
      bool stored(psibase::DbId db, const std::vector<std::uint8_t>& code)
      {
         auto& database = fixture.block.db;
         if (mode.isSubjective)
            database.checkoutSubjective();
         auto abort = psibase::finally{[&]
                                       {
                                          if (mode.isSubjective)
                                             database.abortSubjective();
                                       }};
         return database.kvGetRaw(db, psio::encode(psio::key{}, row(code).key())).has_value();
      }
      // The first call of a transaction to `account`.
      static std::uint32_t call(NativeService&               fixture,
                                psibase::TransactionContext& transaction,
                                psibase::AccountNumber       account)
      {
         auto request    = fixture.action();
         request.service = account;
         psibase::ActionTrace result;
         transaction.execNonTrxAction(0, request, result);
         return NativeService::value(result);
      }
   };

   std::vector<std::uint8_t> wasmModule(std::initializer_list<std::uint8_t> sections)
   {
      std::vector<std::uint8_t> code{0, 'a', 's', 'm', 1, 0, 0, 0};
      code.insert(code.end(), sections);
      return code;
   }

   void leb(std::vector<std::uint8_t>& out, std::uint32_t value)
   {
      for (; value >= 0x80; value >>= 7)
         out.push_back(static_cast<std::uint8_t>(value | 0x80));
      out.push_back(static_cast<std::uint8_t>(value));
   }

   void section(std::vector<std::uint8_t>&       out,
                std::uint8_t                     id,
                const std::vector<std::uint8_t>& body)
   {
      out.push_back(id);
      leb(out, body.size());
      out.insert(out.end(), body.begin(), body.end());
   }

   // What a module built by hand needs to be admitted as a service, and one
   // entry more: `called`, which every service exports, and `start`, which
   // the node calls where there is one, with empty bodies. The caller
   // appends `types` to its type section (they become types `firstType` and
   // `firstType + 1`) and `bodies` to its code section, and emits
   // `functions` and `exports` as given if it declares no other function or
   // export; the two functions are then `firstFunction` (start) and
   // `firstFunction + 1` (called).
   struct EntryPoints
   {
      std::vector<std::uint8_t> types{0x60, 1,    0x7e, 0,    0x60, 5,
                                      0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0};
      std::vector<std::uint8_t> functions, exports;
      std::vector<std::uint8_t> bodies{2, 0, 0x0b, 2, 0, 0x0b};
      EntryPoints(std::uint32_t firstType, std::uint32_t firstFunction)
      {
         leb(functions, firstType);
         leb(functions, firstType + 1);
         exports = {5, 's', 't', 'a', 'r', 't', 0};
         leb(exports, firstFunction);
         exports.insert(exports.end(), {6, 'c', 'a', 'l', 'l', 'e', 'd', 0});
         leb(exports, firstFunction + 1);
      }
   };

   // A service the chain admits and the engine's compiler refuses. No
   // module that occurs naturally is known as of psizam 2e3ef65: the last
   // one used here, a function body with ref.func of a function nothing
   // declares, is now refused by psizam's parser, and psizam's structured
   // corpus of about 8,200 modules has none that admission accepts and
   // wasmtime refuses (the test VmAdmissionCorpus is the evidence, and
   // fails when one appears; gofractally/psibase#2262). The case still has
   // to be handled, because another engine or a later wasmtime may refuse
   // what this one compiles, so the tests make it: a valid service, and a
   // compile hook that fails this engine's compile of it as its compiler
   // would. The hook runs where the compile does, after the code is stored
   // and before the engine's compiler is called.
   constexpr std::string_view compilerRefusal = "refused by the compiler (test hook)";
   std::vector<std::uint8_t>  admittedButRefusedByCompiler()
   {
      const EntryPoints         entry{0, 0};
      std::vector<std::uint8_t> types{2}, declared{2}, exported{2}, bodies{2};
      types.insert(types.end(), entry.types.begin(), entry.types.end());
      declared.insert(declared.end(), entry.functions.begin(), entry.functions.end());
      exported.insert(exported.end(), entry.exports.begin(), entry.exports.end());
      bodies.insert(bodies.end(), entry.bodies.begin(), entry.bodies.end());
      // What tells this module from the other tests' empty service.
      auto code = wasmModule({});
      section(code, 1, types);
      section(code, 3, declared);
      section(code, 7, exported);
      section(code, 10, bodies);
      section(code, 0, {7, 'r', 'e', 'f', 'u', 's', 'e', 'd'});
      return code;
   }
   template <typename Cache>
   void refuseCompileOf(Cache& cache, const psibase::Checksum256& refused)
   {
      cache.setCompileHook(
          [refused](const psibase::Checksum256& hash)
          {
             if (hash == refused)
                throw std::runtime_error(std::string(compilerRefusal));
          });
   }

   // A valid module that takes far longer to compile than to admit:
   // `functions` functions of `steps` arithmetic steps each. `salt` makes
   // otherwise equal modules different code. It is a service: it also has
   // the two entry points.
   std::vector<std::uint8_t> largeModule(std::uint32_t functions,
                                         std::uint32_t steps,
                                         std::uint32_t salt)
   {
      std::vector<std::uint8_t> body{0, 0x20, 0};  // no locals; local.get 0
      for (std::uint32_t i = 0; i < steps; ++i)
      {
         body.push_back(0x41);  // i32.const
         leb(body, (salt + i) & 0x3f);
         body.push_back(i % 3 ? 0x6a : 0x6c);       // i32.add or i32.mul
         body.insert(body.end(), {0x20, 0, 0x73});  // local.get 0; i32.xor
      }
      body.push_back(0x0b);
      const EntryPoints         entry{1, functions};
      std::vector<std::uint8_t> types{3, 0x60, 1, 0x7f, 1, 0x7f};  // type 0: (i32) -> i32
      std::vector<std::uint8_t> declared, exported{2}, code;
      types.insert(types.end(), entry.types.begin(), entry.types.end());
      leb(declared, functions + 2);
      leb(code, functions + 2);
      for (std::uint32_t i = 0; i < functions; ++i)
      {
         declared.push_back(0);
         leb(code, body.size());
         code.insert(code.end(), body.begin(), body.end());
      }
      declared.insert(declared.end(), entry.functions.begin(), entry.functions.end());
      exported.insert(exported.end(), entry.exports.begin(), entry.exports.end());
      code.insert(code.end(), entry.bodies.begin(), entry.bodies.end());
      auto result = wasmModule({});
      section(result, 1, types);
      section(result, 3, declared);
      section(result, 7, exported);
      section(result, 10, code);
      return result;
   }

   bool isWasmtime()
   {
      return psibase::vm::selected().name == "wasmtime";
   }

   // Whether WasmCache::contains reports what is in the cache. On the JITs
   // it does not: nothing is compiled before the first execution and no
   // module is shared, and contains() is the constant true, meaning "never
   // a compile to wait for" (WasmCacheImpl in ExecutionContext.cpp).
   bool cacheReportsModules()
   {
      const auto name = psibase::vm::selected().name;
      return name != "jit1" && name != "jit2";
   }
}  // namespace

TEST_CASE("Service code is admitted when its row is written, in every execution mode")
{
   struct Refused
   {
      std::vector<std::uint8_t> code;
      std::string               reason;
   };
   const std::vector<Refused> refused = {
       {{'n', 'o', 't', ' ', 'a', ' ', 'm', 'o', 'd', 'u', 'l', 'e'}, "invalid native WASM header"},
       // Syntactically valid, against the chain policy: an imported memory,
       // and a memory larger than max_pages (513 pages against 512).
       {wasmModule({2, 7, 1, 0, 0, 2, 0, 1, 0}), "native WASM permits function imports only"},
       {wasmModule({5, 4, 1, 0, 0x81, 0x04}), "native WASM exceeds max_pages"},
       // Passes the declaration check and fails psizam's validator: a
       // function declared to return an i32 that returns nothing.
       {wasmModule({1, 5, 1, 0x60, 0, 1, 0x7f, 3, 2, 1, 0, 10, 4, 1, 2, 0, 0x0b}), ""},
   };
   const auto valid = psizam::read_wasm(PSIBASE_PSIZAM_SERVICE_WASM);

   struct Mode
   {
      const char*     name;
      psibase::DbMode mode;
      bool            producing;
      psibase::DbId   db;
   };
   for (auto [name, mode, producing, db] :
        {Mode{"block being produced", psibase::DbMode::transaction(), true, psibase::DbId::native},
         Mode{"block being applied", psibase::DbMode::transaction(), false, psibase::DbId::native},
         Mode{"speculative", psibase::DbMode::speculative(), true, psibase::DbId::native},
         Mode{"node-local", psibase::DbMode::callback(), true, psibase::DbId::nativeSubjective}})
   {
      INFO(name);
      TempDirectory artifacts;
      NativeService fixture{artifacts.path / "modules"};
      fixture.block.isProducing = producing;
      CodeWriter writer{fixture, mode};
      for (const auto& [code, reason] : refused)
      {
         if (reason.empty())
            CHECK_THROWS(writer.put(db, code));
         else
            CHECK_THROWS_WITH(writer.put(db, code), Catch::Matchers::ContainsSubstring(reason));
         CHECK_FALSE(writer.stored(db, code));
         // Refused code is not compiled. Where the cache says what it holds,
         // it does not hold it; on every engine, nothing was compiled or
         // loaded for it (a JIT compiles only what is executed, and code
         // that is not stored cannot be).
         if (cacheReportsModules())
            CHECK_FALSE(fixture.cache.contains(CodeWriter::row(code).codeHash, {}, 0));
         CHECK(writer.compiled() == 0);
         CHECK(writer.loaded() == 0);
      }
      // A version no float profile is defined for is refused, whatever the code.
      {
         auto unknown      = CodeWriter::row(valid);
         unknown.vmVersion = 7;
         CHECK_THROWS_WITH(writer.put(db, unknown),
                           Catch::Matchers::ContainsSubstring("vmVersion is not supported"));
      }
      CHECK(writer.compiled() == 0);

      CHECK_NOTHROW(writer.put(db, valid));
      CHECK(writer.stored(db, valid));
      // A node applying a block compiles in the background; everything
      // else here has compiled by the time the write returns.
      if (!producing)
         fixture.cache.finishCompiles();
      if (isWasmtime())
      {
         // Compiled where it was stored: in memory and in the artifact
         // store before anything executes it.
         const auto hash = CodeWriter::row(valid).codeHash;
         CHECK(fixture.cache.contains(hash, {}, 0));
         CHECK(writer.compiled() == 1);
         // Written again (removed and re-added): admitted again, not recompiled.
         CHECK_NOTHROW(writer.put(db, valid));
         CHECK(writer.compiled() == 1);
         CHECK(writer.loaded() == 0);
      }
   }
}

TEST_CASE("The first execution of stored code finds it compiled")
{
   if (!isWasmtime())
      SKIP("only wasmtime compiles where the code is stored");
   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   // Other code than the fixture's, deployed to a new account by a write.
   auto code = psizam::read_wasm(PSIBASE_PSIZAM_SERVICE_WASM);
   code.insert(code.end(), {0, 5, 4, 't', 'e', 's', 't'});  // a custom section
   const auto                   hash = CodeWriter::row(code).codeHash;
   const psibase::AccountNumber account{"vm-stored"};
   {
      CodeWriter writer{fixture};
      CHECK_FALSE(fixture.cache.contains(hash, {}, 0));
      writer.put(psibase::DbId::native, code);
      CHECK(writer.compiled() == 1);
      CHECK(fixture.cache.contains(hash, {}, 0));
      psibase::CodeRow row{.codeNum = account, .codeHash = hash};
      fixture.block.db.kvPut(row.db, row.key(), row);
      // Its first execution, in the transaction that stored it and in the next.
      CHECK(NativeService::value(fixture.called(writer.transaction, account)) == 8);
      CHECK(writer.compiled() == 1);
      CHECK(writer.loaded() == 0);
   }
   const auto before = fixture.cache.stats();
   {
      psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                              fixture.trace, psibase::DbMode::transaction()};
      CHECK(CodeWriter::call(fixture, transaction, account) == 8);
   }
   CHECK(fixture.cache.stats().compiled == before.compiled);
   CHECK(fixture.cache.stats().loaded == before.loaded);

   // A node that starts later with the same artifact store loads the module
   // when the code is written (applying the block) and compiles nothing new.
   NativeService restarted{artifacts.path / "modules"};
   CodeWriter    writer{restarted};
   writer.put(psibase::DbId::native, code);
   CHECK(writer.compiled() == 0);
   CHECK(writer.loaded() == 1);
   CHECK(restarted.cache.contains(hash, {}, 0));
}

TEST_CASE("Code the engine's compiler refuses after admission is stored, not a transaction error")
{
   // Such a refusal must not decide the transaction: another engine
   // compiles the code.
   const auto code = admittedButRefusedByCompiler();
   CHECK_NOTHROW(psibase::admitNativeWasm(code, {}, 0));
   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   refuseCompileOf(fixture.cache, CodeWriter::row(code).codeHash);
   CodeWriter    writer{fixture};
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   CHECK(writer.stored(psibase::DbId::native, code));
   if (isWasmtime())
   {
      CHECK_FALSE(fixture.cache.contains(CodeWriter::row(code).codeHash, {}, 0));
      CHECK(writer.compiled() == 0);
      // It fails where it failed before admission moved to the write: at
      // its first execution on this engine.
      const psibase::AccountNumber account{"vm-refused"};
      psibase::CodeRow row{.codeNum = account, .codeHash = CodeWriter::row(code).codeHash};
      fixture.block.db.kvPut(row.db, row.key(), row);
      CHECK_THROWS_WITH(fixture.called(writer.transaction, account),
                        Catch::Matchers::ContainsSubstring(std::string(compilerRefusal)));
   }
}

namespace
{
   struct NullProver : psibase::Prover
   {
      std::vector<char> prove(std::span<const char>, const psibase::Claim&) const override
      {
         return {};
      }
      bool remove(const psibase::Claim&) override { return false; }
      void get(std::vector<psibase::HeldKey>&) const override {}
      void get(std::vector<psibase::ClaimKey>&) const override {}
   };

   // What a chain that is not a debug chain answers to code that imports
   // writeConsole: the text of both nodes.
   const std::string consoleRefused =
       "native WASM imports env.writeConsole, which only a service of a debug chain may";

   // The status row as it was before it had `debug`
   struct StatusRowBefore
   {
      psibase::Checksum256              chainId;
      psibase::BlockHeader              current;
      std::optional<psibase::BlockInfo> head;
      psibase::JointConsensus           consensus;
      PSIO_REFLECT(StatusRowBefore, chainId, current, head, consensus)
   };

   struct Import
   {
      std::string               module, name;
      std::vector<std::uint8_t> params, results;
      std::uint8_t              kind = 0;  // 0 function, 1 table, 2 memory, 3 global
   };
   // A service that only imports: one function type per function import,
   // and the entry points of EntryPoints.
   std::vector<std::uint8_t> importing(const std::vector<Import>& imports)
   {
      std::vector<std::uint8_t> types, section;
      std::uint32_t             functions = 0;
      leb(section, imports.size());
      for (const auto& import : imports)
      {
         leb(section, import.module.size());
         section.insert(section.end(), import.module.begin(), import.module.end());
         leb(section, import.name.size());
         section.insert(section.end(), import.name.begin(), import.name.end());
         section.push_back(import.kind);
         switch (import.kind)
         {
            case 0:
               types.push_back(0x60);
               leb(types, import.params.size());
               types.insert(types.end(), import.params.begin(), import.params.end());
               leb(types, import.results.size());
               types.insert(types.end(), import.results.begin(), import.results.end());
               leb(section, functions++);
               break;
            case 1:
               section.insert(section.end(), {0x70, 0, 0});  // funcref, no maximum, 0 elements
               break;
            case 2:
               section.insert(section.end(), {0, 1});  // no maximum, 1 page
               break;
            default:
               section.insert(section.end(), {0x7f, 0});  // i32, immutable
         }
      }
      const EntryPoints         entry{functions, functions};
      std::vector<std::uint8_t> typeSection, declared{2}, exported{2}, code{2};
      leb(typeSection, functions + 2);
      typeSection.insert(typeSection.end(), types.begin(), types.end());
      typeSection.insert(typeSection.end(), entry.types.begin(), entry.types.end());
      declared.insert(declared.end(), entry.functions.begin(), entry.functions.end());
      exported.insert(exported.end(), entry.exports.begin(), entry.exports.end());
      code.insert(code.end(), entry.bodies.begin(), entry.bodies.end());
      auto result = wasmModule({});
      ::section(result, 1, typeSection);
      ::section(result, 2, section);
      ::section(result, 3, declared);
      ::section(result, 7, exported);
      ::section(result, 10, code);
      return result;
   }
   constexpr std::uint8_t i32 = 0x7f, i64 = 0x7e;
}  // namespace

// doc/consensus/host-api.json is the one table both nodes, both SDKs and the
// import gate (tools/check-wasm-imports.py) read. This holds the node's own
// tables to it: what a service may import and with which signature, and what
// an index service's call of each pays. (The Rust node's is
// psinode-native/tests/host_api_table.rs.)
TEST_CASE("The tables of host functions are those of doc/consensus/host-api.json")
{
   std::ifstream in(PSIBASE_HOST_API_TABLE, std::ios::binary);
   REQUIRE(in.good());
   const std::string   text{std::istreambuf_iterator<char>{in}, {}};
   rapidjson::Document doc;
   doc.Parse(text.data(), text.size());
   REQUIRE(!doc.HasParseError());
   REQUIRE(doc.HasMember("imports"));
   const auto& imports = doc["imports"];
   REQUIRE(imports.IsArray());
   auto types = [](const rapidjson::Value& list)
   {
      std::vector<std::uint8_t> result;
      for (const auto& type : list.GetArray())
      {
         const std::string name = type.GetString();
         REQUIRE((name == "i32" || name == "i64"));
         result.push_back(name == "i32" ? 0x7f : 0x7e);
      }
      return result;
   };
   // The file's imports that `ofTable` chooses, in its order, are one of the
   // node's tables: name, module and signature.
   auto agree = [&](auto ofTable, const std::vector<psibase::NativeHostFunction>& own)
   {
      std::vector<const rapidjson::Value*> listed;
      for (const auto& import : imports.GetArray())
         if (ofTable(std::string_view{import["gate"].GetString()}))
            listed.push_back(&import);
      std::vector<std::string> names, ownNames;
      for (auto import : listed)
         names.push_back((*import)["name"].GetString());
      for (const auto& function : own)
         ownNames.push_back(std::string(function.name));
      CHECK(names == ownNames);
      REQUIRE(listed.size() == own.size());
      for (std::size_t i = 0; i < own.size(); ++i)
      {
         INFO(own[i].name);
         CHECK((*listed[i])["module"].GetString() == own[i].module);
         CHECK(types((*listed[i])["params"]) == own[i].params);
         CHECK(types((*listed[i])["results"]) == own[i].results);
      }
   };
   // What a chain's service imports. The node's table holds the one
   // function of a debug chain too, where the file has it: admission
   // tells them apart by the chain.
   agree([](std::string_view gate) { return gate == "chain" || gate == "debug"; },
         psibase::nativeHostFunctions());
   std::vector<std::string> debug;
   for (const auto& import : imports.GetArray())
      if (import["gate"].GetString() == std::string_view{"debug"})
         debug.push_back(import["name"].GetString());
   CHECK(debug == std::vector<std::string>{std::string(psibase::debugHostFunction)});
   agree([](std::string_view gate) { return gate == "local"; }, psibase::localHostFunctions());
   // (no import with a gate that no table of the node has)
   CHECK(imports.Size() ==
         psibase::nativeHostFunctions().size() + psibase::localHostFunctions().size());

   // What an index service's call pays
   namespace index_gas = psibase::index_gas;
   REQUIRE(doc.HasMember("numbers"));
   const auto& numbers = doc["numbers"];
   auto        number  = [&](const char* name)
   {
      REQUIRE(numbers.HasMember(name));
      return numbers[name]["value"].GetUint64();
   };
   CHECK(number("HOST_CALL") == index_gas::hostCall);
   CHECK(number("DATABASE_CALL") == index_gas::databaseCall);
   CHECK(number("HOST_BYTE") == index_gas::hostByte);
   CHECK(number("SHA256_BYTE") == index_gas::sha256Byte);
   CHECK(number("SCAN_ROW") == index_gas::scanRow);
   CHECK(number("REMOVE_ROW") == index_gas::removeRow);
   // One rule for each import
   CHECK(imports.Size() == std::size(index_gas::rules));
   for (const auto& import : imports.GetArray())
   {
      const std::string name = import["name"].GetString();
      const std::string pays = import["indexGas"].GetString();
      INFO(name << " " << pays);
      const auto want = pays == "refused" ? index_gas::Rule{}
                        : pays == "free"  ? index_gas::charged(0)
                                          : index_gas::charged(number(pays.c_str()));
      CHECK(index_gas::rule(name) == want);
   }
}

TEST_CASE("The host functions a service may import are a fixed table")
{
   // A consensus rule: this list changes only with the chain's rules.
   // name(params)->results, in the order of NativeHostFunctions.hpp.
   std::string table;
   for (const auto& function : psibase::nativeHostFunctions())
   {
      auto types = [](const std::vector<std::uint8_t>& list)
      {
         std::string text;
         for (auto type : list)
            text += type == 0x7f   ? "i"
                    : type == 0x7e ? "I"
                    : type == 0x7d ? "f"
                    : type == 0x7c ? "F"
                                   : "?";
         return text;
      };
      table += std::string(function.module) + "." + std::string(function.name) + "(" +
               types(function.params) + ")" + types(function.results) + " ";
   }
   // i is i32, I is i64.
   CHECK(table ==
         "env.getResult(iii)I env.writeConsole(ii) env.abortMessage(ii) "
         "env.clockTimeGet(ii)i env.getRandom(ii) env.setMaxCpuTime(I) "
         "env.call(IIIiiIii)I env.setRetval(ii) env.kvOpen(iiii)i env.kvOpenAt(iiii)i "
         "env.kvClose(i) env.exportHandles(ii) env.importHandles(ii)I env.kvPut(iiiiii)I "
         "env.kvRemove(iii) env.kvRemoveRange(iiiiiii)I env.kvGet(iiiiii)I "
         "env.kvScan(iiiiiiiiii)I env.kvGetStorageUsage(ii)I env.checkoutSubjective() "
         "env.commitSubjective()i env.abortSubjective() env.socketOpen(ii)i "
         "env.socketSend(iiii)i env.socketSetFlags(iii)i env.readFile(iiii)I "
         "env.emitEvent(iii) env.sha256(iii) env.indexEvent(IiIiiiii)i "
         "env.indexSetRoot(ii) env.indexGasStated()I env.getSequence()I "
         "env.getCalledServices(ii)I ");

   // A module that imports every one of them, as the table has it, is
   // admitted; so is one that imports the same function twice.
   std::vector<Import> all;
   for (const auto& function : psibase::nativeHostFunctions())
      all.push_back({std::string(function.module), std::string(function.name), function.params,
                     function.results});
   CHECK(all.size() == 33);
   // (writeConsole is one of them: the rule of a debug chain)
   using psibase::AdmissionScope;
   CHECK_NOTHROW(psibase::admitNativeWasm(importing(all), {}, 0, AdmissionScope::debugChain));
   all.push_back(all.front());
   all.push_back(all.back());
   CHECK_NOTHROW(psibase::admitNativeWasm(importing(all), {}, 0, AdmissionScope::debugChain));

   // And the engine this node runs links and instantiates that module: the
   // engine provides what admission promises.
   NativeService fixture;
   CodeWriter    writer{fixture};
   auto          code = importing(all);
   // On a chain that is not a debug chain the code is not set
   CHECK_THROWS_WITH(writer.put(psibase::DbId::native, code),
                     Catch::Matchers::Equals(consoleRefused));
   CHECK_FALSE(writer.stored(psibase::DbId::native, code));
   {
      psibase::StatusRow status;
      status.debug = true;
      fixture.block.db.kvPut(status.db, status.key(), status);
   }
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   const psibase::AccountNumber account{"vm-imports"};
   psibase::CodeRow row{.codeNum = account, .codeHash = CodeWriter::row(code).codeHash};
   fixture.block.db.kvPut(row.db, row.key(), row);
   // Its entry points do nothing: calling it succeeds, so it was linked.
   CHECK_NOTHROW(fixture.called(writer.transaction, account));
}

namespace
{
   void sleb(std::vector<std::uint8_t>& out, std::int32_t value)
   {
      for (;;)
      {
         std::uint8_t byte = value & 0x7f;
         value >>= 7;
         if ((value == 0 && !(byte & 0x40)) || (value == -1 && (byte & 0x40)))
         {
            out.push_back(byte);
            return;
         }
         out.push_back(byte | 0x80);
      }
   }

   // A service whose `called` hashes with the host function and traps
   // unless the digest is `expected`. Memory: `expected` at 0, the input at
   // 64, the digest written at `out`. The input is `input`, or with
   // `repeat` that many bytes of input[0], put there by memory.fill.
   std::vector<std::uint8_t> hashing(const std::vector<std::uint8_t>& input,
                                     const std::vector<std::uint8_t>& expected,
                                     std::uint32_t                    out    = 32,
                                     std::uint32_t                    repeat = 0)
   {
      REQUIRE(expected.size() == 32);
      const std::uint32_t length = repeat ? repeat : static_cast<std::uint32_t>(input.size());
      const EntryPoints   entry{1, 1};
      std::vector<std::uint8_t> types{3, 0x60, 3, i32, i32, i32, 0};
      types.insert(types.end(), entry.types.begin(), entry.types.end());
      std::vector<std::uint8_t> imports{1, 3, 'e', 'n', 'v', 6, 's', 'h', 'a', '2', '5', '6', 0, 0};
      std::vector<std::uint8_t> declared{2}, memory{1, 0}, exported{2};
      declared.insert(declared.end(), entry.functions.begin(), entry.functions.end());
      leb(memory, (64 + length + 65535) / 65536 + 1);
      exported.insert(exported.end(), entry.exports.begin(), entry.exports.end());

      std::vector<std::uint8_t> body{0};  // no locals
      auto constant = [&](std::uint32_t value)
      {
         body.push_back(0x41);
         sleb(body, static_cast<std::int32_t>(value));
      };
      if (repeat)
      {
         constant(64);
         constant(input.at(0));
         constant(repeat);
         body.insert(body.end(), {0xfc, 0x0b, 0x00});  // memory.fill
      }
      constant(64);
      constant(length);
      constant(out);
      body.insert(body.end(), {0x10, 0x00});  // call sha256
      for (std::uint32_t word = 0; word < 32; word += 8)
      {
         constant(word);
         body.insert(body.end(), {0x29, 0x00, 0x00});  // i64.load
         constant(out + word);
         body.insert(body.end(), {0x29, 0x00, 0x00});
         body.insert(body.end(), {0x52, 0x04, 0x40, 0x00, 0x0b});  // i64.ne if unreachable end
      }
      body.push_back(0x0b);
      std::vector<std::uint8_t> code{2, 2, 0, 0x0b};  // two bodies; `start` is empty
      leb(code, body.size());
      code.insert(code.end(), body.begin(), body.end());

      std::vector<std::uint8_t> data;
      leb(data, repeat ? 1 : 2);
      data.insert(data.end(), {0, 0x41, 0, 0x0b, 32});
      data.insert(data.end(), expected.begin(), expected.end());
      if (!repeat)
      {
         data.insert(data.end(), {0, 0x41});
         sleb(data, 64);
         data.push_back(0x0b);
         leb(data, input.size());
         data.insert(data.end(), input.begin(), input.end());
      }

      auto result = wasmModule({});
      ::section(result, 1, types);
      ::section(result, 2, imports);
      ::section(result, 3, declared);
      ::section(result, 5, memory);
      ::section(result, 7, exported);
      ::section(result, 10, code);
      ::section(result, 11, data);
      return result;
   }

   std::vector<std::uint8_t> unhex(std::string_view text)
   {
      std::vector<std::uint8_t> result;
      if (text == "-")
         return result;
      REQUIRE(text.size() % 2 == 0);
      auto digit = [](char c) -> std::uint8_t
      { return c <= '9' ? c - '0' : (c | 0x20) - 'a' + 10; };
      for (std::size_t i = 0; i < text.size(); i += 2)
         result.push_back(static_cast<std::uint8_t>(digit(text[i]) << 4 | digit(text[i + 1])));
      return result;
   }

   // The lines of a vector file of the Rust node whose first field is
   // `kind`: fields are separated by a tab, `#` begins a comment line.
   std::vector<std::vector<std::string>> vectorLines(const char* file, std::string_view kind)
   {
      std::ifstream in{file};
      REQUIRE(in.good());
      std::vector<std::vector<std::string>> result;
      for (std::string line; std::getline(in, line);)
      {
         if (line.empty() || line[0] == '#')
            continue;
         std::vector<std::string> fields;
         for (std::size_t begin = 0;;)
         {
            auto end = line.find('\t', begin);
            fields.push_back(line.substr(begin, end - begin));
            if (end == std::string::npos)
               break;
            begin = end + 1;
         }
         if (fields[0] == kind)
            result.push_back(std::move(fields));
      }
      return result;
   }
}  // namespace

TEST_CASE("The host function sha256 gives the digests both nodes are held to")
{
   // The known answers the Rust node runs its host function against
   // (INDEX-THREADS.md, "The sha256 host call"): each is hashed here by a
   // service, through the engine, in a transaction.
   // (a chain of its own each time: a transaction runs 32 services at most)
   auto run = [](const std::vector<std::uint8_t>& code)
   {
      NativeService fixture;
      CodeWriter    writer{fixture};
      REQUIRE_NOTHROW(writer.put(psibase::DbId::native, code));
      const psibase::AccountNumber account{"vm-sha"};
      psibase::CodeRow row{.codeNum = account, .codeHash = CodeWriter::row(code).codeHash};
      fixture.block.db.kvPut(row.db, row.key(), row);
      fixture.called(writer.transaction, account);
   };

   std::size_t count = 0;
   for (const auto& line : vectorLines(PSIBASE_INDEX_BYTES_VECTORS, "sha256"))
   {
      REQUIRE(line.size() == 3);
      const auto input = unhex(line[1]), digest = unhex(line[2]);
      INFO("sha256 of " << input.size() << " bytes");
      CHECK_NOTHROW(run(hashing(input, digest)));
      // The comparison is made: another digest is a trap.
      auto other = digest;
      other[31] ^= 1;
      CHECK_THROWS(run(hashing(input, other)));
      // The digest may be written over its input.
      if (input.size() >= 32)
         CHECK_NOTHROW(run(hashing(input, digest, 64)));
      ++count;
   }
   for (const auto& line : vectorLines(PSIBASE_INDEX_BYTES_VECTORS, "sha256-repeat"))
   {
      REQUIRE(line.size() == 4);
      INFO("sha256 of " << line[2] << " bytes " << line[1]);
      CHECK_NOTHROW(run(hashing(unhex(line[1]), unhex(line[3]), 32, std::stoul(line[2]))));
      ++count;
   }
   CHECK(count == 13);

   // A digest whose 32 bytes are not inside the caller's memory (two pages
   // here) fails the call.
   const auto empty = unhex("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
   CHECK_THROWS(run(hashing({}, empty, 2 * 65536 - 31)));
}

// The host function `vault` (doc/consensus/host-api.md, section 17) on a
// node that has no vault: the bytes are the ones the Rust node's test
// the_reply_of_a_node_without_a_vault holds psinode-vault to
// (rust/node/psinode-vault/src/tests.rs), and the words of the three
// refusals are those of its native_functions.rs.
//
// No service that a node admits reaches a refusal: code that imports
// `vault` is stored for a node-local service only, a node-local service is
// loaded in subjective execution only, and an index thread runs a chain's
// services. They are held here by calling the function as a service of each
// kind would.
TEST_CASE("The vault of a node that has none: the reply says so, and who may not ask is refused")
{
   auto unhexed = [](std::string_view text)
   {
      auto digit = [](char c) -> int { return c <= '9' ? c - '0' : (c | 0x20) - 'a' + 10; };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(digit(text[i]) << 4 | digit(text[i + 1])));
      return result;
   };
   auto hexed = [](std::span<const char> bytes)
   {
      static constexpr char digits[] = "0123456789abcdef";
      std::string           result;
      for (unsigned char byte : bytes)
      {
         result += digits[byte >> 4];
         result += digits[byte & 15];
      }
      return result;
   };
   // The request `spki` of the name `host`, and the two replies
   const std::string_view request =
       "1c0000001c00000020000000240000002400000024000000240000002400000073706b69686f7374";
   const std::string_view noVault =
       "11000000110000002b0000002b0000002b0000000001746865206e6f646520686173206e6f207661756c7420"
       "796574";
   const std::string_view notARequest =
       "11000000110000002c0000002c0000002c00000000016e6f742061207265717565737420746f207468652076"
       "61756c74";
   // A reply that says nothing, and one of the replies to a method that is
   // not a service's to ask (the Rust node's bytes for `public`)
   const std::string_view nothingSaid = "11000000110000001200000012000000120000000000";
   const std::string_view publicIsNotAServices =
       "110000001100000047000000470000004700000000017075626c6963206973206e6f742061206d6574686f64"
       "20612073657276696365206d61792061736b206f6620746865207661756c74";
   // (the types pack to them)
   CHECK(hexed(psio::to_pssz(psibase::VaultRequest{.method = "spki", .name = "host"})) == request);
   CHECK(hexed(psio::to_pssz(psibase::VaultReply{.error = std::string(psibase::vaultNoVault)})) ==
         noVault);
   CHECK(hexed(psio::to_pssz(
             psibase::VaultReply{.error = std::string(psibase::vaultNotARequest)})) == notARequest);
   CHECK(hexed(psio::to_pssz(psibase::VaultReply{})) == nothingSaid);
   // What a service that asks `method` is told when the method is not one
   // of a service's
   auto notAServices = [&](std::string_view method)
   {
      return hexed(psio::to_pssz(psibase::VaultReply{
          .error = std::string(method) + std::string(psibase::vaultNotAServicesMethod)}));
   };
   CHECK(notAServices("public") == publicIsNotAServices);

   NativeService fixture;
   const auto    local = psibase::ExecutionContext::isLocal;
   // The call as a service with `flags` makes it in `mode`: the reply in
   // hex, or the failure
   struct Outcome
   {
      std::string                   reply;
      std::uint32_t                 size = 0;
      std::optional<psibase::Cause> cause;
      std::string                   error;
   };
   auto ask = [&](psibase::DbMode mode, std::uint64_t flags, std::span<const char> bytes,
                  psibase::AccountNumber caller = {})
   {
      if (caller == psibase::AccountNumber{})
         caller = fixture.service;
      psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                              fixture.trace, mode};
      auto                        action = fixture.action();
      psibase::ActionTrace        trace;
      psibase::ActionContext      context{transaction, action, trace};
      HostOfATest                 host{
          {fixture.block.db, transaction, mode, {.codeNum = caller, .flags = flags}, &context}};
      Outcome result;
      try
      {
         result.size  = host.vault(bytes);
         result.reply = hexed(host.result_value);
      }
      catch (const psibase::Failure& failure)
      {
         result.cause = failure.cause;
         result.error = failure.what();
      }
      return result;
   };
   const auto rpc = psibase::DbMode::rpc();

   // A node-local service, in the two subjective modes, privileged or not
   for (auto mode : {psibase::DbMode::rpc(), psibase::DbMode::callback()})
      for (auto flags : {local, local | psibase::CodeRow::isPrivileged})
      {
         const auto answered = ask(mode, flags, unhexed(request));
         CHECK(!answered.cause);
         CHECK(answered.reply == noVault);
         // What is returned is the size of the result
         CHECK(answered.size == noVault.size() / 2);
      }
   // What a request asks decides the answer, as on the Rust node before a
   // vault is made; the other members do not
   auto asking = [](std::string_view method)
   {
      return psio::to_pssz(psibase::VaultRequest{.method     = std::string(method),
                                                 .name       = "any.name",
                                                 .passphrase = "zz",
                                                 .text       = "x",
                                                 .bytes      = std::vector<char>(5, 'd'),
                                                 .file       = {'f'},
                                                 .entropy    = {'e'}});
   };
   const auto xAdmin = psibase::AccountNumber{"x-admin"};
   // Whether it is unlocked: it is not, and that is no error. For any caller
   for (auto caller : {fixture.service, xAdmin})
   {
      const auto answered = ask(rpc, local, asking("unlocked"), caller);
      CHECK(!answered.cause);
      CHECK(answered.reply == nothingSaid);
      CHECK(answered.size == nothingSaid.size() / 2);
   }
   // What needs the vault: there is none. For any caller
   for (const char* method : {"spki", "sign", "mac", "secret", "epoch"})
      for (auto caller : {fixture.service, xAdmin})
      {
         INFO(method);
         CHECK(ask(rpc, local, asking(method), caller).reply == noVault);
      }
   // What is not a service's to ask: the methods of an admin, those of the
   // vault module that the node does not give a service, and what is no
   // method at all. A service is told so, by the method's name
   const char* const others[] = {"public",
                                 "seal",
                                 "open",
                                 "app-sign",
                                 "app-decap",
                                 "challenge",
                                 "unlock",
                                 "state",
                                 "lock",
                                 "approve",
                                 "remove-admin",
                                 "set-secret",
                                 "remove-secret",
                                 "import",
                                 "export",
                                 "prepare",
                                 "activate",
                                 "no such method",
                                 "",
                                 "UNLOCKED",
                                 "unlocked ",
                                 "\xc3\xa9\xc3\xa8"};
   for (const char* method : others)
   {
      INFO(method);
      const auto answered = ask(rpc, local, asking(method));
      CHECK(!answered.cause);
      CHECK(answered.reply == notAServices(method));
      CHECK(answered.size == answered.reply.size() / 2);
      // x-admin asks the same of a node that cannot make a vault yet
      CHECK(ask(rpc, local, asking(method), xAdmin).reply == noVault);
   }
   CHECK(ask(rpc, local, asking("public")).reply == publicIsNotAServices);
   {
      // The whole method is in the reply, however long
      const std::string long300(300, 'm');
      CHECK(ask(rpc, local, asking(long300)).reply == notAServices(long300));
   }

   // Bytes that are no request are told that; the call does not fail. Which
   // bytes are one, and what each is answered: these 25 were given to the
   // Rust node's psinode-vault (a vault in the state "none", asked by a
   // service) and it answers each with the bytes expected here.
   enum class Told
   {
      notARequest,
      noVault,
      nothing,
      notAServices,  // (of the method "")
   };
   struct Bytes
   {
      const char*      what;
      std::string_view hex;
      Told             told;
   };
   const Bytes cases[] = {
       {"no bytes", "", Told::notARequest},
       {"three bytes", "010203", Told::notARequest},
       {"the request", request, Told::noVault},
       {"a reply", noVault, Told::notARequest},
       {"a reply with no error", "11000000110000001200000012000000120000000000", Told::notARequest},
       {"the request without its last byte",
        "1c0000001c00000020000000240000002400000024000000240000002400000073706b69686f73",
        Told::notARequest},
       {"method not UTF-8",
        "1c0000001c000000200000002400000024000000240000002400000024000000ff706b69686f7374",
        Told::notARequest},
       {"name not UTF-8",
        "1c0000001c00000020000000240000002400000024000000240000002400000073706b69ff6f7374",
        Told::notARequest},
       {"passphrase not UTF-8",
        "1c0000001c00000020000000240000002500000025000000250000002500000073706b69686f7374"
        "ff",
        Told::notARequest},
       {"text not UTF-8",
        "1c0000001c00000020000000240000002400000025000000250000002500000073706b69686f7374"
        "ff",
        Told::notARequest},
       {"bytes of one byte ff",
        "1c0000001c00000020000000240000002400000024000000250000002500000073706b69686f7374"
        "ff",
        Told::noVault},
       {"an offset before the one before it",
        "1c0000001c00000020000000240000002000000024000000240000002400000073706b69686f7374",
        Told::notARequest},
       {"an offset past the end",
        "1c0000001c00000020000000240000002400000024000000240000002800000073706b69686f7374",
        Told::notARequest},
       // (what follows the name is the last member's: its end is the end)
       {"the request and one byte",
        "1c0000001c00000020000000240000002400000024000000240000002400000073706b69686f7374"
        "00",
        Told::noVault},
       // (a request of a later text, with a member more, is still a request)
       {"8 members, the last an optional that is there",
        "20000000200000002400000028000000280000002800000028000000280000002800000073706b69"
        "686f73740178",
        Told::noVault},
       {"8 members, the last a text",
        "20000000200000002400000028000000280000002800000028000000280000002800000073706b69"
        "686f737478",
        Told::noVault},
       {"8 members, the last empty",
        "20000000200000002400000028000000280000002800000028000000280000002800000073706b69"
        "686f7374",
        Told::noVault},
       // (one with a member less is not)
       {"6 members", "18000000180000001c0000002000000020000000200000002000000073706b69686f7374",
        Told::notARequest},
       // (the header says where the members begin, and the first begins there)
       {"a gap before the first member",
        "1c000000200000002400000028000000280000002800000028000000280000000000000073706b69"
        "686f7374",
        Told::notARequest},
       {"a header that cuts a member",
        "1d0000001d0000002100000025000000250000002500000025000000250000000073706b69686f73"
        "74",
        Told::notARequest},
       {"a header of 0xffffffff",
        "ffffffff1c00000020000000240000002400000024000000240000002400000073706b69686f7374",
        Told::notARequest},
       {"a header of zero", "00000000", Told::notARequest},
       {"the header alone", "1c000000", Told::notARequest},
       {"all members empty", "1c0000001c0000001c0000001c0000001c0000001c0000001c0000001c000000",
        Told::notAServices},
       {"method unlocked",
        "1c0000001c000000240000002400000024000000240000002400000024000000756e6c6f636b6564",
        Told::nothing},
   };
   for (const auto& item : cases)
   {
      INFO(item.what);
      const auto answered = ask(rpc, local, unhexed(item.hex));
      CHECK(!answered.cause);
      switch (item.told)
      {
         case Told::notARequest:
            CHECK(answered.reply == notARequest);
            break;
         case Told::noVault:
            CHECK(answered.reply == noVault);
            break;
         case Told::nothing:
            CHECK(answered.reply == nothingSaid);
            break;
         case Told::notAServices:
            CHECK(answered.reply == notAServices(""));
            break;
      }
      CHECK(answered.size == answered.reply.size() / 2);
   }

   // Who may not ask at all: the call fails, with the cause `refused`.
   // Not in subjective execution, whoever asks
   for (auto mode :
        {psibase::DbMode::transaction(), psibase::DbMode::speculative(), psibase::DbMode::verify()})
      for (auto flags : {std::uint64_t{0}, local, local | psibase::CodeRow::isPrivileged})
      {
         const auto refused = ask(mode, flags, unhexed(request));
         CHECK(refused.cause == psibase::Cause::refused);
         CHECK(refused.error == "The vault is only available during subjective execution");
      }
   // A service of the chain, privileged or not
   for (auto mode : {psibase::DbMode::rpc(), psibase::DbMode::callback()})
      for (auto flags : {std::uint64_t{0}, std::uint64_t{psibase::CodeRow::isPrivileged}})
      {
         const auto refused = ask(mode, flags, unhexed(request));
         CHECK(refused.cause == psibase::Cause::refused);
         CHECK(refused.error == "Service is not allowed to ask the node's vault");
      }
   // On an index thread, by the rule every index service's call is held to
   {
      const auto refused = ask(psibase::DbMode::index(0), 0, unhexed(request));
      CHECK(refused.cause == psibase::Cause::refused);
      CHECK(refused.error == "an index service cannot call vault");
      CHECK(psibase::index_gas::rule("vault").refused);
   }
   // The one who may not ask is refused before the bytes are looked at: a
   // span that is not in the caller's memory fails the call of one who may
   {
      const auto                  mode = psibase::DbMode::rpc();
      psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                              fixture.trace, mode};
      auto                        action = fixture.action();
      psibase::ActionTrace        trace;
      psibase::ActionContext      context{transaction, action, trace};
      for (auto flags : {std::uint64_t{0}, local})
      {
         HostOfATest host{{fixture.block.db,
                           transaction,
                           mode,
                           {.codeNum = fixture.service, .flags = flags},
                           &context}};
         host.begin();
         try
         {
            host.psibase::NativeFunctions::vault(4, 1 << 20);
            FAIL("the call was answered");
         }
         catch (const psibase::Failure& failure)
         {
            if (flags & local)
            {
               CHECK(failure.cause == psibase::Cause::argument);
               CHECK(std::string(failure.what()) == "host span is outside linear memory");
            }
            else
            {
               CHECK(failure.cause == psibase::Cause::refused);
               CHECK(std::string(failure.what()) ==
                     "Service is not allowed to ask the node's vault");
            }
         }
      }
   }
}

TEST_CASE("The host functions of node-local services are not part of the chain's rule")
{
   // What only a node-local service may import (the node's file store) is
   // a separate list: code that a transaction puts on chain is refused if
   // it imports any of them, as it would be for a function that does not
   // exist, so the list can grow without changing which code is valid.
   std::string names;
   for (const auto& function : psibase::localHostFunctions())
      names += std::string(function.name) + " ";
   CHECK(names == "fileAppend fileCommit fileRemove fileSize fileRead socketSubscribe eventsRegion "
                  "eventsWait vault ");

   for (const auto& function : psibase::localHostFunctions())
   {
      for (const auto& other : psibase::nativeHostFunctions())
         CHECK(other.name != function.name);
      std::vector<Import> one{{std::string(function.module), std::string(function.name),
                               function.params, function.results}};
      // The chain's rule
      CHECK_THROWS_WITH(psibase::admitNativeWasm(importing(one), {}, 0),
                        Catch::Matchers::ContainsSubstring("is not a host function"));
      // no more a debug chain's
      CHECK_THROWS_WITH(
          psibase::admitNativeWasm(importing(one), {}, 0, psibase::AdmissionScope::debugChain),
          Catch::Matchers::ContainsSubstring("is not a host function"));
      // A node-local service
      CHECK_NOTHROW(
          psibase::admitNativeWasm(importing(one), {}, 0, psibase::AdmissionScope::local));
   }
}

// doc/consensus/host-api.md, section 6. The texts are the Rust node's
// (psinode-native, write_console_is_imported_on_a_debug_chain_only).
TEST_CASE("writeConsole is imported by a service of a debug chain only")
{
   using psibase::AdmissionScope;
   const auto refused = Catch::Matchers::Equals(consoleRefused);
   const psibase::NativeHostFunction* console = nullptr;
   for (const auto& function : psibase::nativeHostFunctions())
      if (function.name == psibase::debugHostFunction)
         console = &function;
   REQUIRE(console);
   CHECK(console->name == "writeConsole");
   const std::vector<Import> one{{"env", "writeConsole", console->params, console->results}};
   CHECK_THROWS_WITH(psibase::admitNativeWasm(importing(one), {}, 0), refused);
   CHECK_THROWS_WITH(psibase::admitNativeWasm(importing(one), {}, 0, AdmissionScope::chain),
                     refused);
   CHECK_NOTHROW(psibase::admitNativeWasm(importing(one), {}, 0, AdmissionScope::debugChain));
   CHECK_NOTHROW(psibase::admitNativeWasm(importing(one), {}, 0, AdmissionScope::local));
   // It is refused before its signature is looked at
   const std::vector<Import> wrong{{"env", "writeConsole", {0x7f}, {}}};
   CHECK_THROWS_WITH(psibase::admitNativeWasm(importing(wrong), {}, 0), refused);
   CHECK_THROWS_WITH(
       psibase::admitNativeWasm(importing(wrong), {}, 0, AdmissionScope::debugChain),
       Catch::Matchers::ContainsSubstring("with a signature that is not the host function's"));
   // Every other function of the table is a chain's whatever its status
   for (const auto& function : psibase::nativeHostFunctions())
   {
      if (function.name == psibase::debugHostFunction)
         continue;
      INFO(function.name);
      const std::vector<Import> other{{std::string(function.module), std::string(function.name),
                                       function.params, function.results}};
      CHECK_NOTHROW(psibase::admitNativeWasm(importing(other), {}, 0));
      CHECK_NOTHROW(psibase::admitNativeWasm(importing(other), {}, 0, AdmissionScope::debugChain));
   }
}

TEST_CASE("The chain's debug status is the genesis record's")
{
   static const bool registered = []
   {
      psibase::ExecutionContext::registerHostFunctions();
      return true;
   }();
   (void)registered;
   const psibase::NativeHostFunction* console = nullptr;
   for (const auto& function : psibase::nativeHostFunctions())
      if (function.name == psibase::debugHostFunction)
         console = &function;
   REQUIRE(console);
   // Two services that do nothing; one imports writeConsole
   const auto quiet = importing({});
   const auto loud =
       importing({{std::string(console->module), "writeConsole", console->params, console->results}});

   struct Booted
   {
      // Of the genesis transaction, or of the end of its block
      std::string error;
      // The status row of the block that was written
      std::optional<psibase::StatusRow> status;
      std::vector<char>                 row;
   };
   // A genesis block. A genesis transaction has one action, and a block
   // one genesis transaction that is applied, so a block sees a second
   // record only after the transaction of the first failed: each of
   // `records` but the last is the record of a genesis transaction whose
   // one service is no module (it fails after its `debug` was taken); the
   // last installs `code` as the transaction service.
   auto boot = [&](const std::vector<std::uint8_t>&                           code,
                   const std::vector<std::optional<bool>>&                    records,
                   const std::function<void(psibase::BlockContext&)>&         beforeEnd = {}) -> Booted
   {
      TempDirectory           directory;
      psibase::SharedDatabase database{directory.path,
                                       {64ull << 20, 64ull << 20, 64ull << 20, 64ull << 20}};
      psibase::WasmCache      cache{4};
      psibase::SystemContext  system{database,
                                     cache,
                                     {},
                                     std::make_shared<psibase::WatchdogManager>(),
                                     std::make_shared<psibase::Sockets>(database)};
      auto                    writer = database.createWriter();
      psibase::BlockContext   block{system, database.getHead(), writer, true};
      block.start();
      block.callStartBlock();
      Booted result;
      for (std::size_t i = 0; i < records.size(); ++i)
      {
         const bool                      last = i + 1 == records.size();
         const std::vector<std::uint8_t> none{'n', 'o', ' ', 'm', 'o', 'd', 'u', 'l', 'e'};
         const auto&                     stored = last ? code : none;
         psibase::GenesisActionData      genesis;
         genesis.debug = records[i];
         genesis.services.push_back(psibase::genesisServiceOfModule(
             psibase::transactionServiceNum, psibase::CodeRow::isPrivileged, 0, stored));
         psibase::Transaction transaction;
         transaction.actions.push_back(psibase::Action{.rawData = psio::to_pssz(genesis)});
         psibase::SignedTransaction signedTransaction;
         signedTransaction.transaction = psio::shared_pssz<psibase::Transaction>{transaction};
         psibase::TransactionTrace trace;
         result.error.clear();
         try
         {
            block.pushTransaction(std::move(signedTransaction), trace, std::nullopt, true, true);
            if (trace.error)
               result.error = *trace.error;
         }
         catch (const std::exception& e)
         {
            result.error = trace.error.value_or(e.what());
         }
         // (a record that is not the last fails, for its code or because it
         // differs; the block goes on to the next either way)
         if (!last)
         {
            INFO("record " << i);
            CHECK(!result.error.empty());
            CHECK(block.needGenesisAction);
         }
      }
      if (!result.error.empty())
         return result;
      try
      {
         if (beforeEnd)
            beforeEnd(block);
         auto [revision, id] = block.writeRevision(NullProver{}, psibase::Claim{});
         database.setHead(*writer, revision);
      }
      catch (const std::exception& e)
      {
         result.error = e.what();
         return result;
      }
      psibase::BlockContext head{system, database.getHead()};
      if (auto row = head.db.kvGetRaw(psibase::StatusRow::db, psio::to_key(psibase::statusKey())))
      {
         result.row.assign(row->begin(), row->end());
         result.status = psio::from_pssz<psibase::StatusRow>(psio::trusted{result.row});
      }
      return result;
   };

   // A genesis service that imports writeConsole, on a chain that is not a
   // debug chain: absent is false
   for (std::optional<bool> debug : {std::optional<bool>{}, std::optional<bool>{false}})
   {
      auto booted = boot(loud, {debug});
      CHECK(booted.error == consoleRefused);
      CHECK_FALSE(booted.status.has_value());
   }
   // A chain that is not a debug chain: its row does not have the member,
   // so it has the bytes it had before there was one
   for (std::optional<bool> debug : {std::optional<bool>{}, std::optional<bool>{false}})
   {
      auto booted = boot(quiet, {debug});
      CHECK(booted.error == "");
      REQUIRE(booted.status.has_value());
      CHECK_FALSE(booted.status->isDebug());
      CHECK_FALSE(booted.status->debug.has_value());
      StatusRowBefore before{booted.status->chainId, booted.status->current,
                             booted.status->head, booted.status->consensus};
      CHECK(psio::to_pssz(before) == booted.row);
   }
   // A debug chain: the service is admitted, and the row says so
   for (const auto& code : {loud, quiet})
   {
      auto booted = boot(code, {true});
      CHECK(booted.error == "");
      REQUIRE(booted.status.has_value());
      CHECK(booted.status->isDebug());
      CHECK(booted.status->debug == std::optional<bool>{true});
   }
   // One block has one status: every genesis record of it says the same,
   // by meaning
   CHECK(boot(quiet, {true, true}).error == "");
   CHECK(boot(quiet, {{}, false, {}}).error == "");
   CHECK(boot(quiet, {true, false}).error == "the genesis records differ in debug");
   CHECK(boot(quiet, {true, {}}).error == "the genesis records differ in debug");
   CHECK(boot(quiet, {{}, true}).error == "the genesis records differ in debug");
   CHECK(boot(quiet, {false, false, true}).error == "the genesis records differ in debug");
   // The genesis block's services write the row unchecked; at the end of
   // the block it is the record's or there is no block
   auto set = [](std::optional<bool> debug)
   {
      return [debug](psibase::BlockContext& block)
      {
         auto status = block.db.kvGet<psibase::StatusRow>(psibase::StatusRow::db, psibase::statusKey());
         REQUIRE(status.has_value());
         status->debug = debug;
         block.db.kvPut(psibase::StatusRow::db, status->key(), *status);
      };
   };
   const std::string differs = "the status row's debug is not the genesis record's";
   CHECK(boot(quiet, {true}, set({})).error == differs);
   CHECK(boot(quiet, {true}, set(false)).error == differs);
   CHECK(boot(quiet, {{}}, set(true)).error == differs);
   CHECK(boot(quiet, {false}, set(true)).error == differs);
   CHECK(boot(quiet, {{}}, set(false)).error == "");
   CHECK(boot(quiet, {true}, set(true)).error == "");
}

TEST_CASE("No write of the status row changes the chain's debug status")
{
   const auto fixed = Catch::Matchers::Equals("the chain's debug status does not change");
   NativeService fixture;
   CodeWriter    writer{fixture};
   auto&         db  = fixture.block.db;
   const auto    key = psio::to_key(psibase::statusKey());
   auto stored = [&]
   { return db.kvGet<psibase::StatusRow>(psibase::StatusRow::db, psibase::statusKey()).value(); };
   auto put = [&](const psibase::StatusRow& row)
   { writer.putRaw(psibase::DbId::native, key, psio::to_pssz(row)); };

   // A chain that is not a debug chain: no write makes it one
   psibase::StatusRow row;
   db.kvPut(psibase::StatusRow::db, row.key(), row);
   CHECK_FALSE(stored().isDebug());
   CHECK_NOTHROW(put(row));
   row.debug = false;
   CHECK_NOTHROW(put(row));  // absent is false
   CHECK(stored().debug == std::optional<bool>{false});
   row.debug = true;
   CHECK_THROWS_WITH(put(row), fixed);
   CHECK_FALSE(stored().isDebug());

   // A debug chain: no write ends it
   db.kvPut(psibase::StatusRow::db, row.key(), row);
   CHECK(stored().isDebug());
   CHECK_NOTHROW(put(row));
   for (std::optional<bool> debug : {std::optional<bool>{}, std::optional<bool>{false}})
   {
      row.debug = debug;
      CHECK_THROWS_WITH(put(row), fixed);
   }
   CHECK(stored().isDebug());
}

TEST_CASE("Code that imports what the node does not provide is refused when it is stored")
{
   struct Refused
   {
      const char*         what;
      std::vector<Import> imports;
      std::string         reason;
   };
   const Import setRetval{"env", "setRetval", {i32, i32}, {}};
   const std::vector<Refused> refused = {
       {"unknown name",
        {setRetval, {"env", "nosuch", {i32}, {}}},
        "native WASM imports env.nosuch, which is not a host function"},
       {"wrong parameter types",
        {{"env", "setRetval", {i32, i64}, {}}},
        "native WASM imports env.setRetval with a signature that is not the host function's"},
       {"missing parameter",
        {{"env", "setRetval", {i32}, {}}},
        "native WASM imports env.setRetval with a signature that is not the host function's"},
       {"wrong result type",
        {{"env", "setRetval", {i32, i32}, {i32}}},
        "native WASM imports env.setRetval with a signature that is not the host function's"},
       {"another module",
        {{"wasi_snapshot_preview1", "setRetval", {i32, i32}, {}}},
        "native WASM imports wasi_snapshot_preview1.setRetval, which is not a host function"},
       {"a memory", {{"env", "memory", {}, {}, 2}}, "native WASM permits function imports only"},
       {"a table", {{"env", "table", {}, {}, 1}}, "native WASM permits function imports only"},
       {"a global", {{"env", "global", {}, {}, 3}}, "native WASM permits function imports only"},
   };
   for (const auto& [what, imports, reason] : refused)
   {
      INFO(what);
      CHECK_THROWS_WITH(psibase::admitNativeWasm(importing(imports), {}, 0),
                        Catch::Matchers::ContainsSubstring(reason));
   }

   // Through the write of the code row, in every execution mode.
   struct Mode
   {
      const char*     name;
      psibase::DbMode mode;
      bool            producing;
      psibase::DbId   db;
   };
   for (auto [name, mode, producing, db] :
        {Mode{"block being produced", psibase::DbMode::transaction(), true, psibase::DbId::native},
         Mode{"block being applied", psibase::DbMode::transaction(), false, psibase::DbId::native},
         Mode{"speculative", psibase::DbMode::speculative(), true, psibase::DbId::native},
         Mode{"node-local", psibase::DbMode::callback(), true, psibase::DbId::nativeSubjective}})
   {
      NativeService fixture;
      fixture.block.isProducing = producing;
      CodeWriter writer{fixture, mode};
      for (const auto& [what, imports, reason] : refused)
      {
         INFO(name << ", " << what);
         const auto code = importing(imports);
         CHECK_THROWS_WITH(writer.put(db, code), Catch::Matchers::ContainsSubstring(reason));
         CHECK_FALSE(writer.stored(db, code));
      }
      CHECK(writer.compiled() == 0);
      const auto good = importing({setRetval, setRetval});
      CHECK_NOTHROW(writer.put(db, good));
      CHECK(writer.stored(db, good));
   }
}

namespace
{
   struct Export
   {
      std::string               name;
      std::vector<std::uint8_t> params, results;
      std::uint8_t              kind = 0;  // 0 function, 2 memory, 3 global
   };
   // A module with `imported` imports of env.setRetval, then one function per
   // function export in order (so the n-th has index imported + n), one
   // memory and one global.
   std::vector<std::uint8_t> exporting(const std::vector<Export>& exports, std::uint32_t imported)
   {
      std::uint32_t functions = 0;
      for (const auto& e : exports)
         functions += e.kind == 0;
      std::vector<std::uint8_t> types, imports, declared, exported, code;
      leb(types, functions + 1);
      types.insert(types.end(), {0x60, 2, 0x7f, 0x7f, 0});  // type 0: env.setRetval
      leb(imports, imported);
      for (std::uint32_t i = 0; i < imported; ++i)
         imports.insert(imports.end(),
                        {3, 'e', 'n', 'v', 9, 's', 'e', 't', 'R', 'e', 't', 'v', 'a', 'l', 0, 0});
      leb(declared, functions);
      leb(exported, exports.size());
      leb(code, functions);
      std::uint32_t function = 0;
      for (const auto& e : exports)
      {
         leb(exported, e.name.size());
         exported.insert(exported.end(), e.name.begin(), e.name.end());
         exported.push_back(e.kind);
         if (e.kind != 0)
         {
            exported.push_back(0);  // the memory, or the global
            continue;
         }
         types.push_back(0x60);
         leb(types, e.params.size());
         types.insert(types.end(), e.params.begin(), e.params.end());
         leb(types, e.results.size());
         types.insert(types.end(), e.results.begin(), e.results.end());
         leb(declared, function + 1);
         leb(exported, imported + function);
         code.insert(code.end(), {3, 0, 0x00, 0x0b});  // no locals; unreachable; end
         ++function;
      }
      auto result = wasmModule({});
      section(result, 1, types);
      section(result, 2, imports);
      section(result, 3, declared);
      section(result, 5, {1, 0, 1});                 // one memory of one page
      section(result, 6, {1, 0x7f, 0, 0x41, 0, 0x0b});  // one immutable i32 global
      section(result, 7, exported);
      section(result, 10, code);
      return result;
   }
}  // namespace

TEST_CASE("The entry points a service exports have their fixed signatures")
{
   // doc/consensus/host-api.md, section 9, and the exports of host-api.json
   const Export called{"called", {i64, i64, i64, i32, i32}, {}},
       alloc{"psibase_alloc", {i32}, {i32}}, start{"start", {i64}, {}},
       serve{"serve", {i32, i32}, {}}, processTransaction{"processTransaction", {i32, i32}, {}},
       recv{"recv", {i32, i32}, {}}, close{"close", {i32, i32}, {}};

   // Admitted, and where admission says they are. Function indices count
   // the imported functions first.
   {
      auto found = psibase::admitNativeWasm(
                       exporting({start, called, serve, processTransaction}, 0), {}, 0)
                       .entryPoints;
      CHECK(found == psibase::NativeEntryPoints{0u, 1u, 2u, 3u});
      found = psibase::admitNativeWasm(
                  exporting({serve, {"other", {i32}, {i32}}, called, start}, 3), {}, 0)
                  .entryPoints;
      CHECK(found == psibase::NativeEntryPoints{6u, 5u, 3u, std::nullopt});
      // called is all a service must have; other exports are its own.
      found = psibase::admitNativeWasm(
                  exporting({{"other", {i64}, {i64}}, called, {"memory", {}, {}, 2}, start}, 1),
                  {}, 0)
                  .entryPoints;
      CHECK(found == psibase::NativeEntryPoints{3u, 2u, std::nullopt, std::nullopt});
      found = psibase::admitNativeWasm(
                  exporting({{"other", {i64}, {i64}}, called, {"memory", {}, {}, 2}}, 1), {}, 0)
                  .entryPoints;
      CHECK(found == psibase::NativeEntryPoints{std::nullopt, 2u});
      // Every entry the node knows, each where it is
      found = psibase::admitNativeWasm(
                  exporting({called, alloc, start, serve, processTransaction, recv, close}, 2),
                  {}, 0)
                  .entryPoints;
      CHECK(found == psibase::NativeEntryPoints{4u, 2u, 5u, 6u, 7u, 8u, 3u});
   }

   // A module without called is refused, by name: no other entry stands in
   // for it. start is required of no module.
   struct Missing
   {
      std::string         what;
      std::vector<Export> exports;
      std::string         reason;
   };
   const std::string noCalled =
       "native WASM must export called, a function (i64, i64, i64, i32, i32) -> ()";
   const std::vector<Missing> missing = {
       {"no called", {start, serve, processTransaction}, noCalled},
       {"every entry but called", {alloc, start, serve, processTransaction, recv, close}, noCalled},
       {"no entry", {{"other", {i64}, {i64}}}, noCalled},
       {"no export at all", {}, noCalled},
       // The name on something that is not the entry point does not count.
       {"called under another name", {{"Called", {i64, i64, i64, i32, i32}, {}}, start}, noCalled},
   };
   for (const auto& [what, exports, reason] : missing)
   {
      INFO(what);
      CHECK_THROWS_WITH(psibase::admitNativeWasm(exporting(exports, 2), {}, 0),
                        Catch::Matchers::ContainsSubstring(reason));
   }
   CHECK_THROWS_WITH(psibase::admitNativeWasm(wasmModule({}), {}, 0),
                     Catch::Matchers::ContainsSubstring(noCalled));

   struct Refused
   {
      std::string what;
      Export      exported;
      std::string reason;
   };
   std::vector<Refused> refused;
   for (const auto& [entry, signature] :
        {std::pair{called, "(i64, i64, i64, i32, i32) -> ()"}, std::pair{alloc, "(i32) -> i32"},
         std::pair{start, "(i64) -> ()"}, std::pair{serve, "(i32, i32) -> ()"},
         std::pair{processTransaction, "(i32, i32) -> ()"}, std::pair{recv, "(i32, i32) -> ()"},
         std::pair{close, "(i32, i32) -> ()"}})
   {
      const auto reason =
          "native WASM export " + entry.name + " must be a function " + signature;
      // (every entry has a parameter)
      auto wrongType          = entry;
      wrongType.params.back() = entry.params.back() == i32 ? i64 : i32;
      auto extra              = entry;
      extra.params.push_back(i64);
      auto missing = entry;
      missing.params.pop_back();
      // A result where there is none, none where there is one
      auto result = entry;
      if (entry.results.empty())
         result.results = {i32};
      else
         result.results.clear();
      refused.push_back({entry.name + ": wrong parameter type", wrongType, reason});
      refused.push_back({entry.name + ": one parameter too many", extra, reason});
      refused.push_back({entry.name + ": one parameter too few", missing, reason});
      refused.push_back({entry.name + ": another result", result, reason});
      refused.push_back({entry.name + ": a global", {entry.name, {}, {}, 3}, reason});
      refused.push_back({entry.name + ": a memory", {entry.name, {}, {}, 2}, reason});
   }
   for (const auto& [what, exported, reason] : refused)
   {
      INFO(what);
      CHECK_THROWS_WITH(psibase::admitNativeWasm(exporting({exported}, 2), {}, 0),
                        Catch::Matchers::ContainsSubstring(reason));
   }

   // Through the write of the code row, in every execution mode.
   struct Mode
   {
      const char*     name;
      psibase::DbMode mode;
      bool            producing;
      psibase::DbId   db;
   };
   for (auto [name, mode, producing, db] :
        {Mode{"block being produced", psibase::DbMode::transaction(), true, psibase::DbId::native},
         Mode{"block being applied", psibase::DbMode::transaction(), false, psibase::DbId::native},
         Mode{"speculative", psibase::DbMode::speculative(), true, psibase::DbId::native},
         Mode{"node-local", psibase::DbMode::callback(), true, psibase::DbId::nativeSubjective}})
   {
      NativeService fixture;
      fixture.block.isProducing = producing;
      CodeWriter writer{fixture, mode};
      for (const auto& [what, exported, reason] : refused)
      {
         INFO(name << ", " << what);
         const auto code = exporting({exported}, 1);
         CHECK_THROWS_WITH(writer.put(db, code), Catch::Matchers::ContainsSubstring(reason));
         CHECK_FALSE(writer.stored(db, code));
      }
      for (const auto& [what, exports, reason] : missing)
      {
         INFO(name << ", " << what);
         const auto code = exporting(exports, 1);
         CHECK_THROWS_WITH(writer.put(db, code), Catch::Matchers::ContainsSubstring(reason));
         CHECK_FALSE(writer.stored(db, code));
      }
      CHECK(writer.compiled() == 0);
      // The required one and no other: admitted.
      const auto least = exporting({called}, 1);
      CHECK_NOTHROW(writer.put(db, least));
      CHECK(writer.stored(db, least));
      const auto good = exporting({start, called, serve, processTransaction}, 1);
      CHECK_NOTHROW(writer.put(db, good));
      CHECK(writer.stored(db, good));
      // And it runs: the node calls start and called.
      const psibase::AccountNumber account{"vm-entry"};
      psibase::CodeRow row{.codeNum = account, .codeHash = CodeWriter::row(good).codeHash};
      if (db == psibase::DbId::native)
      {
         fixture.block.db.kvPut(row.db, row.key(), row);
         // Its start is `unreachable`: reached means found and called.
         CHECK_THROWS_WITH(fixture.called(writer.transaction, account),
                           Catch::Matchers::ContainsSubstring("unreachable"));
      }
   }
}

TEST_CASE("A damaged stored artifact is discarded and the service compiled again")
{
   if (!isWasmtime())
      SKIP("counts compiles, which only the wasmtime engine reports");
   TempDirectory artifacts;
   const auto    directory = artifacts.path / "modules";
   auto          run       = [&]
   {
      NativeService               fixture{directory};
      psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                              fixture.trace, psibase::DbMode::transaction()};
      CHECK(NativeService::value(fixture.run(transaction)) == 8);
      return fixture.cache.stats();
   };
   auto only = [&]
   {
      std::vector<std::filesystem::path> files;
      for (const auto& entry : std::filesystem::directory_iterator(directory))
         files.push_back(entry.path());
      REQUIRE(files.size() == 1);
      return files.front();
   };
   auto stats = run();
   CHECK(stats.compiled == 1);
   CHECK(stats.loaded == 0);
   stats = run();
   CHECK(stats.compiled == 0);
   CHECK(stats.loaded == 1);
   CHECK(stats.discarded == 0);

   const auto file   = only();
   const auto size   = std::filesystem::file_size(file);
   auto       damage = [&](auto change)
   {
      {
         std::fstream io(file, std::ios::in | std::ios::out | std::ios::binary);
         REQUIRE(io);
         change(io);
      }
      auto result = run();
      CHECK(result.discarded == 1);
      CHECK(result.compiled == 1);
      CHECK(result.loaded == 0);
      // What replaced it is good again.
      CHECK(std::filesystem::file_size(only()) == size);
      result = run();
      CHECK(result.discarded == 0);
      CHECK(result.loaded == 1);
   };
   // One bit of native code.
   damage(
       [&](std::fstream& io)
       {
          io.seekg(size / 2);
          char byte = io.get();
          io.seekp(size / 2);
          io.put(byte ^ 1);
       });
   // The digest itself.
   damage(
       [&](std::fstream& io)
       {
          io.seekp(size - 1);
          io.put('\x5a');
          io.seekp(size - 2);
          io.put('\xa5');
       });
   // Cut short.
   {
      std::filesystem::resize_file(file, size / 2);
      auto result = run();
      CHECK(result.discarded == 1);
      CHECK(result.compiled == 1);
   }
   // An artifact that is intact but stored under another key (a file moved
   // by hand) is not this module's.
   {
      auto moved = file;
      moved.replace_filename(std::string(64, '0') + ".pzam");
      std::filesystem::rename(only(), moved);
      psibase::NativeAotCache      cache{directory};
      psibase::NativeAotCache::Key zero{};
      CHECK_FALSE(cache.load(zero).has_value());
      CHECK(cache.discarded() == 1);
      CHECK(std::filesystem::is_empty(directory));
   }
}

TEST_CASE("A node's compiled modules survive a restart under its database's cache root")
{
   if (!isWasmtime())
      SKIP("counts compiles, which only the wasmtime engine reports");
   TempDirectory data;
   bool          clear = false;
   auto          run   = [&]
   {
      // The database of a node that is stopped and started again. (The
      // fixture's chain is a new one each time; the modules are the node's.)
      psibase::SharedDatabase node{data.path / "node",
                                   {64ull << 20, 64ull << 20, 64ull << 20, 64ull << 20}};
      auto store = std::make_unique<psibase::NativeAotDatabase>(node.cacheRoot());
      if (clear)
         store->clear();
      auto artifacts = std::make_shared<psibase::NativeAotCache>(std::move(store));
      CHECK(artifacts->usable());
      NativeService               fixture{artifacts};
      psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                              fixture.trace, psibase::DbMode::transaction()};
      CHECK(NativeService::value(fixture.run(transaction)) == 8);
      return fixture.cache.stats();
   };
   auto stats = run();
   CHECK(stats.compiled == 1);
   CHECK(stats.loaded == 0);
   // Restarted: the module is loaded, not compiled.
   stats = run();
   CHECK(stats.compiled == 0);
   CHECK(stats.loaded == 1);
   CHECK(stats.discarded == 0);
   // The cache root is cleared: one compile, and it is back.
   clear = true;
   stats = run();
   CHECK(stats.compiled == 1);
   CHECK(stats.loaded == 0);
   clear = false;
   stats = run();
   CHECK(stats.compiled == 0);
   CHECK(stats.loaded == 1);
}

TEST_CASE("Storing code bills the same with and without a compiled module")
{
   if (!isWasmtime())
      SKIP("only wasmtime compiles where the code is stored");
   using namespace std::chrono;
   // The rule: admission is billed, and looking the module up, compiling it
   // and storing it are not, so a write of code does not fail a CPU limit
   // without a compiled module that it passes with one.
   //
   // The compile is given a known length, longer than the limit, instead
   // of being measured: how long a real compile takes beside the rest of
   // the write is the machine's and the scheduler's to say. The sleep is
   // that length, on the thread that compiles; it orders nothing.
   const auto compileTime = milliseconds(500);
   const auto limit       = compileTime / 2;

   TempDirectory     artifacts;
   NativeService     fixture{artifacts.path / "modules"};
   std::atomic<bool> slow{false};
   fixture.cache.setCompileHook(
       [&](const psibase::Checksum256&)
       {
          if (slow)
             std::this_thread::sleep_for(compileTime);
       });
   struct Cost
   {
      nanoseconds   wall, billed;
      std::uint64_t compiled;
   };
   auto store = [&](const std::vector<std::uint8_t>& code)
   {
      CodeWriter writer{fixture};
      slow = true;
      // The wall time is read outside the billed time on both sides, so it
      // contains all of it: what it has more is what was not billed.
      const auto start = steady_clock::now();
      writer.transaction.setWatchdog(writer.transaction.getBillableTime() + limit);
      const auto billedBefore = writer.transaction.getBillableTime();
      CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
      const auto billed = writer.transaction.getBillableTime() - billedBefore;
      Cost       cost{steady_clock::now() - start, billed, writer.compiled()};
      slow = false;
      CHECK(writer.stored(psibase::DbId::native, code));
      // A transaction over its limit can start no service.
      CHECK_NOTHROW(fixture.called(writer.transaction, fixture.peer));
      fixture.block.db.kvRemoveRaw(psibase::DbId::native,
                                   psio::encode(psio::key{}, CodeWriter::row(code).key()));
      return cost;
   };
   // A small module: its admission, the one thing billed, is far below a
   // millisecond of work, so the limit is hundreds of times what it needs.
   const auto code = largeModule(40, 4, 1);
   const auto cold = store(code);
   const auto warm = store(code);
   INFO("module " << code.size() << " bytes, compile lengthened by "
                  << duration_cast<microseconds>(compileTime).count() << " us, limit "
                  << duration_cast<microseconds>(limit).count() << " us; cold wall "
                  << cold.wall.count() / 1000 << " us, billed " << cold.billed.count() / 1000
                  << " us; warm wall " << warm.wall.count() / 1000 << " us, billed "
                  << warm.billed.count() / 1000 << " us");
   CHECK(cold.compiled == 1);
   CHECK(warm.compiled == 0);
   // None of the compile is in the bill. This is exact, whatever the
   // scheduler does: the compile lasted at least `compileTime`, and the wall
   // time is the billed time and what was not billed.
   CHECK(cold.wall - cold.billed >= compileTime);
   // The write that had to compile, for longer than the whole limit, passed
   // the limit like the one that did not, and the transaction went on
   // (above). These three read a clock against the limit, as the rule
   // itself does: what is billed is admission, against a limit of a quarter
   // of a second.
   CHECK(cold.wall > limit);
   CHECK(cold.billed < limit);
   CHECK(warm.billed < limit);
}

namespace
{
   // Holds every compile from wasm where it is about to start, and records
   // the thread it is on. Declare it before the fixture whose cache it is
   // attached to, and release it before that fixture goes.
   struct CompileGate
   {
      std::mutex                   mutex;
      std::condition_variable      changed;
      bool                         open = true;
      std::vector<std::thread::id> threads;

      void attach(psibase::WasmCache& cache)
      {
         cache.setCompileHook(
             [this](const psibase::Checksum256&)
             {
                std::unique_lock lock{mutex};
                threads.push_back(std::this_thread::get_id());
                changed.notify_all();
                changed.wait(lock, [&] { return open; });
             });
      }
      void close()
      {
         std::lock_guard lock{mutex};
         open = false;
      }
      void release()
      {
         {
            std::lock_guard lock{mutex};
            open = true;
         }
         changed.notify_all();
      }
      // Compiles started so far.
      std::size_t count()
      {
         std::lock_guard lock{mutex};
         return threads.size();
      }
      void awaitStarted(std::size_t compiles)
      {
         std::unique_lock lock{mutex};
         changed.wait(lock, [&] { return threads.size() >= compiles; });
      }
      // The same, for no longer than `limit`: whether they have started.
      bool awaitStarted(std::size_t compiles, std::chrono::nanoseconds limit)
      {
         std::unique_lock lock{mutex};
         return changed.wait_for(lock, limit, [&] { return threads.size() >= compiles; });
      }
      // Whether any compile since `from` ran on the calling thread.
      bool compiledHere(std::size_t from = 0)
      {
         std::lock_guard lock{mutex};
         return std::find(threads.begin() + from, threads.end(), std::this_thread::get_id()) !=
                threads.end();
      }
   };

   // The fixture's service under another hash: code no cache has seen.
   std::vector<std::uint8_t> otherService(std::uint8_t salt)
   {
      auto code = psizam::read_wasm(PSIBASE_PSIZAM_SERVICE_WASM);
      code.insert(code.end(), {0, 2, 1, salt});  // a custom section named by one byte
      return code;
   }

   // Stores code as a block that was applied before this node started left
   // it: the rows, and no compiled module.
   void storeUncompiled(NativeService&                   fixture,
                        psibase::AccountNumber           account,
                        const std::vector<std::uint8_t>& code)
   {
      auto record = CodeWriter::row(code);
      fixture.block.db.kvPut(record.db, record.key(), record);
      psibase::CodeRow row{.codeNum = account, .codeHash = record.codeHash};
      fixture.block.db.kvPut(row.db, row.key(), row);
   }
}  // namespace

TEST_CASE("A producer's queued transaction never compiles the code it stores")
{
   if (!isWasmtime())
      SKIP("observes compiles, which only the wasmtime engine reports");
   CompileGate   gate;
   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   auto          release = psibase::finally{[&] { gate.release(); }};
   gate.attach(fixture.cache);
   CodeWriter writer{fixture};
   // What ForkDb::pushTransaction sets around a transaction from the queue.
   fixture.block.deferUncompiledCode = true;
   const auto before                 = gate.count();

   // Compiled already, as the speculative run leaves it: stored, no compile.
   const auto cached = largeModule(40, 4, 1);
   fixture.cache.compileAhead(CodeWriter::row(cached).codeHash,
                              {reinterpret_cast<const char*>(cached.data()), cached.size()}, {}, 0);
   const auto compiledBefore = gate.count();
   CHECK(compiledBefore == before + 1);
   CHECK_NOTHROW(writer.put(psibase::DbId::native, cached));
   CHECK(writer.stored(psibase::DbId::native, cached));
   CHECK(gate.count() == compiledBefore);
   CHECK_FALSE(fixture.block.deferral.has_value());

   // Not compiled: not in this block. The write itself goes on (the
   // transaction is discarded when it ends, BlockContext::exec), nothing
   // is compiled on this thread, and a compile is under way on another.
   // What the producer does with a transaction that is marked like this is
   // in "A deferred transaction leaves no result".
   const auto code = largeModule(40, 4, 2);
   const auto hash = CodeWriter::row(code).codeHash;
   const auto next = largeModule(40, 4, 5);
   gate.close();
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   CHECK(fixture.block.deferral.has_value());
   gate.awaitStarted(compiledBefore + 1);
   CHECK_FALSE(gate.compiledHere(compiledBefore));
   // The same transaction stores more code: its compile is started too, so
   // one deferral is enough for all of it.
   CHECK_NOTHROW(writer.put(psibase::DbId::native, next));
   gate.awaitStarted(compiledBefore + 2);
   CHECK_FALSE(gate.compiledHere(compiledBefore));
   // Offered again while the compile is in flight: deferred again, and no
   // further compile is started.
   fixture.block.deferral.reset();
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   CHECK(fixture.block.deferral.has_value());
   CHECK_FALSE(fixture.cache.awaitCompile(hash, {}, 0, std::chrono::nanoseconds(0)));
   CHECK_FALSE(fixture.cache.contains(hash, {}, 0));
   CHECK(gate.count() == compiledBefore + 2);

   // The compile finishes: the next offer is taken, without a compile.
   gate.release();
   fixture.cache.finishCompiles();
   CHECK(fixture.cache.contains(hash, {}, 0));
   fixture.block.deferral.reset();
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   CHECK_NOTHROW(writer.put(psibase::DbId::native, next));
   CHECK_FALSE(fixture.block.deferral.has_value());
   CHECK(writer.stored(psibase::DbId::native, code));
   CHECK(gate.count() == compiledBefore + 2);
   CHECK_FALSE(gate.compiledHere(compiledBefore));
}

TEST_CASE("Code this node's compiler refuses does not keep a producer deferring")
{
   if (!isWasmtime())
      SKIP("the refusal is wasmtime's");
   // Admitted by the chain, refused by the compiler (by the hook).
   const auto code = admittedButRefusedByCompiler();
   const auto hash = CodeWriter::row(code).codeHash;

   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   refuseCompileOf(fixture.cache, hash);
   CodeWriter    writer{fixture};
   fixture.block.deferUncompiledCode = true;
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   CHECK(fixture.block.deferral.has_value());
   CHECK(fixture.cache.awaitCompile(hash, {}, 0));
   CHECK_FALSE(fixture.cache.contains(hash, {}, 0));
   // The compile ended without a module. The transaction is taken, as it
   // is by a producer on an engine that compiles this code.
   fixture.block.deferral.reset();
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   CHECK_FALSE(fixture.block.deferral.has_value());
   CHECK(writer.stored(psibase::DbId::native, code));
}

namespace
{
   // An engine cache that compiles on threads of its own, as the LLVM AOT
   // adapter does, reduced to what WasmCache asks of one. A compile it is
   // given "ends" when the test says how.
   struct FakeBackgroundCache : psibase::vm::Cache
   {
      bool        module    = false;
      bool        compiling = false;
      bool        refuses   = false;
      std::size_t compiles  = 0;

      std::vector<std::span<const char>> span() const override { return {}; }
      void compileAhead(const psibase::Checksum256&,
                        std::span<const char>,
                        const psibase::VMOptions&,
                        std::uint8_t) override
      {
         ++compiles;
         compiling = true;
      }
      bool contains(const psibase::Checksum256&,
                    const psibase::VMOptions&,
                    std::uint8_t) const override
      {
         return module;
      }
      bool refused(const psibase::Checksum256&,
                   const psibase::VMOptions&,
                   std::uint8_t) const override
      {
         return refuses;
      }
      bool compilesInBackground() const override { return true; }
      bool awaitCompile(const psibase::Checksum256&,
                        const psibase::VMOptions&,
                        std::uint8_t,
                        std::optional<std::chrono::nanoseconds>) override
      {
         return !compiling;
      }
      std::size_t compilesInFlight() const override { return compiling ? 1 : 0; }
   };
}  // namespace

TEST_CASE("A producer's deferral asks the engine whether the compiler refused the code")
{
   // WasmCache::mustDefer over an engine that compiles in the background,
   // which no engine built here does: the outcome of a compile is the
   // engine's to report (vm::Cache::refused), and nothing is inferred from
   // a compile having been started and the module being absent.
   auto                       engine = std::make_shared<FakeBackgroundCache>();
   psibase::WasmCache         cache{psibase::vm::selected(), engine};
   const psibase::Checksum256 hash{};
   const std::vector<char>    wasm{0, 'a', 's', 'm'};
   std::size_t                read = 0;
   auto                       code = [&]
   {
      ++read;
      return std::span<const char>(wasm);
   };

   // The interface's default: an engine that records nothing refuses nothing.
   struct Plain : psibase::vm::Cache
   {
      std::vector<std::span<const char>> span() const override { return {}; }
      void compileAhead(const psibase::Checksum256&,
                        std::span<const char>,
                        const psibase::VMOptions&,
                        std::uint8_t) override
      {
      }
   };
   CHECK_FALSE(Plain{}.refused(hash, {}, 0));

   // Absent: a compile is started and the transaction deferred.
   CHECK(cache.mustDefer(hash, code, {}, 0));
   CHECK(engine->compiles == 1);
   // In flight: deferred, and no second compile.
   CHECK(cache.mustDefer(hash, code, {}, 0));
   CHECK(engine->compiles == 1);
   // The compile ended and left a module: taken.
   engine->compiling = false;
   engine->module    = true;
   CHECK_FALSE(cache.mustDefer(hash, code, {}, 0));
   // The module has been evicted. A compile was started here before and is
   // over, and there is no module; the engine does not say it refused the
   // code, so it is compiled again and the transaction deferred.
   engine->module = false;
   CHECK(cache.mustDefer(hash, code, {}, 0));
   CHECK(engine->compiles == 2);
   // That compile ends without a module and the engine reports the
   // refusal: the transaction goes on, and no further compile is started.
   engine->compiling = false;
   engine->refuses   = true;
   CHECK_FALSE(cache.mustDefer(hash, code, {}, 0));
   CHECK_FALSE(cache.mustDefer(hash, code, {}, 0));
   CHECK(engine->compiles == 2);
   // The code was read only for the two compiles.
   CHECK(read == 2);
   // A backend made since (first use) withdraws the refusal; evicted again,
   // it defers again.
   engine->refuses = false;
   CHECK(cache.mustDefer(hash, code, {}, 0));
   CHECK(engine->compiles == 3);
}

TEST_CASE("A producer defers code that was compiled and has since been evicted")
{
   if (!isWasmtime())
      SKIP("observes compiles, which only the wasmtime engine reports");
   // "A compile this producer started has ended and there is no module"
   // does not mean the compiler refused the code: the module may have been
   // compiled and then have left the memory cache and the artifact store.
   // The producer must then defer again, not compile where it stands. The
   // engine reports a refusal itself (vm::Cache::refused); this module was
   // never refused, so nothing says so.
   CompileGate   gate;
   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   auto          release = psibase::finally{[&] { gate.release(); }};
   gate.attach(fixture.cache);
   CodeWriter writer{fixture};
   fixture.block.deferUncompiledCode = true;

   const auto code = largeModule(40, 4, 21);
   const auto hash = CodeWriter::row(code).codeHash;
   // Deferred once; the compile this producer started leaves the module.
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   REQUIRE(fixture.block.deferral.has_value());
   fixture.cache.finishCompiles();
   REQUIRE(fixture.cache.contains(hash, {}, 0));

   // Evicted: from the store, and from memory by more modules than the
   // memory cache holds.
   std::error_code ignored;
   for (const auto& entry : std::filesystem::recursive_directory_iterator(artifacts.path, ignored))
      if (entry.is_regular_file(ignored))
         std::filesystem::remove(entry.path(), ignored);
   for (int i = 0; i < 8; ++i)
   {
      const auto other = largeModule(40, 4, 30 + i);
      fixture.cache.compileAhead(CodeWriter::row(other).codeHash,
                                 {reinterpret_cast<const char*>(other.data()), other.size()}, {},
                                 0);
   }
   for (const auto& entry : std::filesystem::recursive_directory_iterator(artifacts.path, ignored))
      if (entry.is_regular_file(ignored))
         std::filesystem::remove(entry.path(), ignored);
   REQUIRE_FALSE(fixture.cache.contains(hash, {}, 0));

   // Offered again: deferred, and compiled on a compile thread.
   const auto before = gate.count();
   gate.close();
   fixture.block.deferral.reset();
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   CHECK(fixture.block.deferral.has_value());
   gate.awaitStarted(before + 1);
   CHECK_FALSE(gate.compiledHere(before));
   gate.release();
   fixture.cache.finishCompiles();
   CHECK(fixture.cache.contains(hash, {}, 0));
   CHECK(gate.count() == before + 1);
   fixture.block.deferral.reset();
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   CHECK_FALSE(fixture.block.deferral.has_value());
   CHECK(writer.stored(psibase::DbId::native, code));
}

TEST_CASE("A producer's queued transaction never compiles a service it executes")
{
   if (!isWasmtime())
      SKIP("observes compiles, which only the wasmtime engine reports");
   const psibase::AccountNumber account{"vm-cold"};
   const auto                   code = otherService(1);
   const auto                   hash = CodeWriter::row(code).codeHash;
   auto                         request = [&](NativeService& fixture)
   {
      auto result    = fixture.action();
      result.service = account;
      return result;
   };

   CompileGate   gate;
   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   auto          release = psibase::finally{[&] { gate.release(); }};
   gate.attach(fixture.cache);
   storeUncompiled(fixture, account, code);
   fixture.block.deferUncompiledCode = true;
   gate.close();
   {
      psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                              fixture.trace, psibase::DbMode::transaction()};
      psibase::ActionTrace        trace;
      CHECK_THROWS_AS(transaction.execNonTrxAction(0, request(fixture), trace),
                      psibase::TransactionDeferred);
      CHECK(fixture.block.deferral.has_value());
   }
   gate.awaitStarted(1);
   CHECK_FALSE(gate.compiledHere());
   gate.release();
   CHECK(fixture.cache.awaitCompile(hash, {}, 0));
   {
      psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                              fixture.trace, psibase::DbMode::transaction()};
      CHECK(CodeWriter::call(fixture, transaction, account) == 8);
   }
   CHECK(gate.count() == 1);

   // What the block itself runs outside queued transactions (callbacks,
   // queries) compiles where it needs the module: there is no later block
   // for it. A callback of the same block, another cold service.
   const psibase::AccountNumber other{"vm-cold2"};
   storeUncompiled(fixture, other, otherService(2));
   {
      psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                              fixture.trace, psibase::DbMode::callback()};
      CHECK(CodeWriter::call(fixture, transaction, other) == 8);
   }
   CHECK(gate.count() == 2);
   CHECK(gate.compiledHere(1));

   // A node that restarts has the modules stored: nothing is deferred and
   // nothing compiled, the module is loaded where it is needed.
   NativeService restarted{artifacts.path / "modules"};
   storeUncompiled(restarted, account, code);
   restarted.block.deferUncompiledCode = true;
   {
      psibase::TransactionContext transaction{restarted.block, restarted.signedTransaction,
                                              restarted.trace, psibase::DbMode::transaction()};
      CHECK(CodeWriter::call(restarted, transaction, account) == 8);
   }
   CHECK(restarted.cache.stats().compiled == 0);
   CHECK(restarted.cache.stats().loaded == 1);
}

TEST_CASE("A deferred transaction leaves no result and is applied once its code is compiled")
{
   if (!isWasmtime())
      SKIP("observes compiles, which only the wasmtime engine reports");
   // A transaction service that accepts everything: start, called and
   // processTransaction, all empty, and psibase_alloc with one page of
   // memory, since the node places the transaction for processTransaction.
   const EntryPoints         entry{0, 0};
   std::vector<std::uint8_t> types{4}, declared{4}, exported{4}, bodies{4};
   types.insert(types.end(), entry.types.begin(), entry.types.end());
   types.insert(types.end(), {0x60, 2, 0x7f, 0x7f, 0});
   types.insert(types.end(), {0x60, 1, 0x7f, 1, 0x7f});
   declared.insert(declared.end(), entry.functions.begin(), entry.functions.end());
   declared.insert(declared.end(), {2, 3});
   exported.insert(exported.end(), entry.exports.begin(), entry.exports.end());
   for (auto [name, function] : {std::pair<std::string, std::uint8_t>{"processTransaction", 2},
                                 std::pair<std::string, std::uint8_t>{"psibase_alloc", 3}})
   {
      exported.push_back(static_cast<std::uint8_t>(name.size()));
      exported.insert(exported.end(), name.begin(), name.end());
      exported.insert(exported.end(), {0, function});
   }
   bodies.insert(bodies.end(), entry.bodies.begin(), entry.bodies.end());
   bodies.insert(bodies.end(), {2, 0, 0x0b});
   // (psibase_alloc: every size is given the bytes from 16 on)
   bodies.insert(bodies.end(), {4, 0, 0x41, 16, 0x0b});
   auto code = wasmModule({});
   section(code, 1, types);
   section(code, 3, declared);
   section(code, 5, {1, 0, 1});
   section(code, 7, exported);
   section(code, 10, bodies);
   const auto hash = CodeWriter::row(code).codeHash;

   psibase::Transaction unsignedTransaction;
   unsignedTransaction.actions.push_back(psibase::Action{});
   psibase::SignedTransaction pushed;
   pushed.transaction = psio::shared_pssz<psibase::Transaction>{unsignedTransaction};

   // What a node that had the module all along records.
   psibase::TransactionTrace              expected;
   // The three sections of a block's body, packed
   auto sectionsOf = [](const psibase::Block& block)
   { return psio::to_pssz(std::tuple(block.transactions, block.subjectiveData, block.proofs)); };
   std::vector<char> expectedBlock;
   {
      TempDirectory artifacts;
      NativeService fixture{artifacts.path / "modules"};
      storeUncompiled(fixture, psibase::transactionServiceNum, code);
      fixture.block.active = true;
      fixture.cache.compileAhead(hash, {reinterpret_cast<const char*>(code.data()), code.size()},
                                 {}, 0);
      fixture.block.deferUncompiledCode = true;
      REQUIRE_NOTHROW(
          fixture.block.pushTransaction(psibase::SignedTransaction{pushed}, expected, std::nullopt));
      expectedBlock = sectionsOf(fixture.block.current);
   }

   CompileGate   gate;
   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   auto          release = psibase::finally{[&] { gate.release(); }};
   gate.attach(fixture.cache);
   storeUncompiled(fixture, psibase::transactionServiceNum, code);
   fixture.block.active              = true;
   fixture.block.deferUncompiledCode = true;
   gate.close();
   {
      psibase::TransactionTrace trace;
      auto                      offered = pushed;
      CHECK_THROWS_AS(fixture.block.pushTransaction(std::move(offered), trace, std::nullopt),
                      psibase::TransactionDeferred);
      // No result of any kind, and the transaction is as it was offered.
      CHECK_FALSE(trace.error.has_value());
      CHECK(fixture.block.current.transactions.empty());
      CHECK(fixture.block.transactionBytes == 0);
      CHECK_FALSE(offered.subjectiveData.has_value());
      CHECK(psio::to_pssz(offered) == psio::to_pssz(pushed));
      // The block goes on.
      CHECK(fixture.block.active);
      CHECK_FALSE(fixture.block.deferral.has_value());
   }
   gate.awaitStarted(1);
   CHECK_FALSE(gate.compiledHere());
   gate.release();
   CHECK(fixture.cache.awaitCompile(hash, {}, 0));
   psibase::TransactionTrace trace;
   CHECK_NOTHROW(
       fixture.block.pushTransaction(psibase::SignedTransaction{pushed}, trace, std::nullopt));
   CHECK(gate.count() == 1);
   // What is recorded is what the node that never deferred recorded.
   CHECK_FALSE(trace.error.has_value());
   CHECK(trace.error == expected.error);
   CHECK(trace.actionTraces.size() == expected.actionTraces.size());
   CHECK(sectionsOf(fixture.block.current) == expectedBlock);
}

TEST_CASE("A node applying a block does not wait for a compile where the code is stored")
{
   if (!isWasmtime())
      SKIP("observes compiles, which only the wasmtime engine reports");
   const auto                   code = otherService(3);
   const auto                   hash = CodeWriter::row(code).codeHash;
   const psibase::AccountNumber account{"vm-applied"};

   CompileGate   gate;
   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   auto          release = psibase::finally{[&] { gate.release(); }};
   gate.attach(fixture.cache);
   fixture.block.isProducing = false;
   CodeWriter writer{fixture};
   const auto before = gate.count();
   gate.close();
   // The write returns although the compile cannot finish.
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   CHECK(writer.stored(psibase::DbId::native, code));
   gate.awaitStarted(before + 1);
   CHECK_FALSE(gate.compiledHere(before));
   CHECK_FALSE(fixture.cache.contains(hash, {}, 0));
   CHECK(writer.compiled() == 0);

   // The same block calls the new code: its first execution waits for that
   // compile instead of starting another.
   //
   // The compile is held while the execution shows which of the two it
   // does, and is let go from another thread. An execution that starts a
   // compile of its own enters the gate: that is an event, the gate opens
   // at once and the count below is wrong. An execution that waits gives
   // no sign a test can see (it is blocked inside WasmCache, which reports
   // no waiter), so for it the gate opens when `held` has passed.
   //
   // `held` orders nothing that is asserted. Whenever the gate opens, the
   // execution finds the one compile in flight or its module, and every
   // check below holds. It only bounds how late the execution may arrive
   // at the cache and still find the compile held, which is what makes a
   // second compile visible: on a machine too loaded for that, the test
   // shows less, and does not fail.
   const auto       held = std::chrono::milliseconds(200);
   psibase::CodeRow row{.codeNum = account, .codeHash = hash};
   fixture.block.db.kvPut(row.db, row.key(), row);
   bool        second = false;
   std::thread opener{[&]
                      {
                         second = gate.awaitStarted(before + 2, held);
                         gate.release();
                      }};
   CHECK(NativeService::value(fixture.called(writer.transaction, account)) == 8);
   opener.join();
   CHECK_FALSE(second);
   CHECK(gate.count() == before + 1);
   CHECK_FALSE(gate.compiledHere(before));
   CHECK(writer.compiled() == 1);
}

TEST_CASE("A speculative run gives up on a compile that takes too long, and the compile is stopped")
{
   if (!isWasmtime())
      SKIP("observes compiles, which only the wasmtime engine reports");
   const auto code = largeModule(40, 4, 3);
   const auto hash = CodeWriter::row(code).codeHash;

   CompileGate   gate;
   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   auto          release = psibase::finally{[&] { gate.release(); }};
   gate.attach(fixture.cache);
   CHECK(fixture.cache.speculativeCompileWait() == std::chrono::seconds(5));
   {
      // The writer's own run is speculative too, and the first to execute
      // the fixture's service: it waits for that compile, under the node's
      // bound. The short bound is set once that is done and the gate is
      // closed, so the only compile it is ever measured against is one that
      // cannot finish: the run gives up because the bound passed, however
      // fast or slow the machine is.
      CodeWriter writer{fixture, psibase::DbMode::speculative()};
      const auto before = gate.count();
      gate.close();
      fixture.cache.setSpeculativeCompileWait(std::chrono::milliseconds(20));
      CHECK_THROWS_WITH(writer.put(psibase::DbId::native, code),
                        Catch::Matchers::ContainsSubstring("took too long to compile"));
      CHECK_FALSE(writer.stored(psibase::DbId::native, code));
      CHECK_FALSE(fixture.block.deferral.has_value());
      // The compile was on its own thread, and that thread is still where
      // the gate holds it: the compile is in flight until it returns.
      gate.awaitStarted(before + 1);
      CHECK_FALSE(gate.compiledHere(before));
      CHECK_FALSE(fixture.cache.awaitCompile(hash, {}, 0, std::chrono::nanoseconds(0)));
      // Let go, it finds itself abandoned: it ends without a module.
      gate.release();
      fixture.cache.finishCompiles();
      CHECK_FALSE(fixture.cache.contains(hash, {}, 0));
      CHECK(gate.count() == before + 1);
      CHECK(writer.compiled() == 0);
      CHECK(fixture.cache.stats().compilesAbandoned == 1);
   }
   // The transaction is sent again: its run compiles the code again, under
   // the bound again, and this time in time.
   fixture.cache.setSpeculativeCompileWait(std::chrono::seconds(5));
   CodeWriter writer{fixture, psibase::DbMode::speculative()};
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   CHECK(writer.stored(psibase::DbId::native, code));
   CHECK(writer.compiled() == 1);
   CHECK(fixture.cache.contains(hash, {}, 0));
   CHECK(fixture.cache.stats().compilesAbandoned == 1);
}

TEST_CASE("Speculative runs start no more compiles than the node allows at once")
{
   if (!isWasmtime())
      SKIP("observes compiles, which only the wasmtime engine reports");
   CompileGate   gate;
   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   auto          release = psibase::finally{[&] { gate.release(); }};
   gate.attach(fixture.cache);
   CodeWriter writer{fixture, psibase::DbMode::speculative()};
   fixture.cache.setSpeculativeCompileWait(std::chrono::milliseconds(1));
   const auto before = gate.count();
   gate.close();
   const auto cap = psibase::WasmCache::maxSpeculativeCompiles;
   // Each is given up when its bound passes, and abandoned. It counts
   // until its thread is out of the compiler, and the gate holds it there.
   for (std::uint32_t i = 0; i < cap; ++i)
      CHECK_THROWS_WITH(writer.put(psibase::DbId::native, largeModule(40, 4, 10 + i)),
                        Catch::Matchers::ContainsSubstring("took too long to compile"));
   gate.awaitStarted(before + cap);
   const auto beyond = largeModule(40, 4, 10 + cap);
   CHECK_THROWS_WITH(writer.put(psibase::DbId::native, beyond),
                     Catch::Matchers::ContainsSubstring("compiling as many services"));
   CHECK_FALSE(writer.stored(psibase::DbId::native, beyond));
   // Code whose compile was just given up is not compiled again so soon,
   // whether or not its thread has returned: no further compile.
   CHECK_THROWS_WITH(writer.put(psibase::DbId::native, largeModule(40, 4, 10)),
                     Catch::Matchers::ContainsSubstring("is not being retried until"));
   CHECK(fixture.cache.stats().compilesNotRetried == 1);
   // A block being applied is not refused: its compile queues.
   CHECK(fixture.cache.compileInBackground(
             CodeWriter::row(beyond).codeHash,
             {reinterpret_cast<const char*>(beyond.data()), beyond.size()}, {}, 0) ==
         psibase::WasmCache::CompileStart::started);
   CHECK(gate.count() == before + cap);

   // Their threads return: the places are free again, and nothing was
   // compiled but the block's module.
   gate.release();
   fixture.cache.finishCompiles();
   CHECK(gate.count() == before + cap + 1);
   CHECK(fixture.cache.stats().compilesAbandoned == cap);
   CHECK(writer.compiled() == 1);
   for (std::uint32_t i = 0; i < cap; ++i)
      CHECK_FALSE(
          fixture.cache.contains(CodeWriter::row(largeModule(40, 4, 10 + i)).codeHash, {}, 0));
   fixture.cache.setSpeculativeCompileWait(std::chrono::seconds(5));
   for (std::uint32_t i = 0; i < cap; ++i)
      CHECK_NOTHROW(writer.put(psibase::DbId::native, largeModule(40, 4, 10 + i)));
   CHECK_NOTHROW(writer.put(psibase::DbId::native, beyond));
   CHECK(writer.stored(psibase::DbId::native, beyond));
}

TEST_CASE("An engine whose compiler cannot be stopped compiles on after the bound")
{
   // What the node does over an engine that offers no handle (the
   // interface's default, vm::Cache::makeCompileCancel): the run is given
   // up when the bound passes, the compile keeps its place until it ends by
   // itself, and it leaves its module. Any engine, no compiler: the fake's
   // compile ends when the test says.
   struct Unstoppable : psibase::vm::Cache
   {
      std::mutex              mutex;
      std::condition_variable changed;
      bool                    open     = false;
      bool                    module   = false;
      std::size_t             compiles = 0;

      std::vector<std::span<const char>> span() const override { return {}; }
      void compileAhead(const psibase::Checksum256&,
                        std::span<const char>,
                        const psibase::VMOptions&,
                        std::uint8_t) override
      {
         std::unique_lock lock{mutex};
         ++compiles;
         changed.wait(lock, [&] { return open; });
         module = true;
      }
      bool contains(const psibase::Checksum256&,
                    const psibase::VMOptions&,
                    std::uint8_t) const override
      {
         std::lock_guard lock{const_cast<std::mutex&>(mutex)};
         return module;
      }
   };
   using Start = psibase::WasmCache::CompileStart;
   using Wait  = psibase::WasmCache::CompileWait;
   auto                       engine = std::make_shared<Unstoppable>();
   psibase::WasmCache         cache{psibase::vm::selected(), engine};
   const psibase::Checksum256 hash{};
   const std::vector<char>    wasm{0, 'a', 's', 'm'};
   CHECK(engine->makeCompileCancel() == nullptr);

   cache.setSpeculativeCompileWait(std::chrono::milliseconds(1));
   auto first = cache.compileForSpeculativeRun(hash, wasm, {}, 0);
   CHECK(first.start == Start::started);
   CHECK(first.wait == Wait::inFlight);
   // Still compiling: a second run joins it and is given up the same way.
   auto second = cache.compileForSpeculativeRun(hash, wasm, {}, 0);
   CHECK(second.start == Start::inFlight);
   CHECK(second.wait == Wait::inFlight);
   CHECK_FALSE(cache.awaitCompile(hash, {}, 0, std::chrono::nanoseconds(0)));
   // The node stopping changes nothing for it either.
   cache.abandonSpeculativeCompiles();
   CHECK_FALSE(cache.awaitCompile(hash, {}, 0, std::chrono::nanoseconds(0)));
   {
      std::lock_guard lock{engine->mutex};
      engine->open = true;
   }
   engine->changed.notify_all();
   cache.finishCompiles();
   CHECK(cache.contains(hash, {}, 0));
   CHECK(engine->compiles == 1);
   CHECK(cache.stats().compilesAbandoned == 0);
   auto third = cache.compileForSpeculativeRun(hash, wasm, {}, 0);
   CHECK(third.start == Start::ready);
   CHECK(third.wait == Wait::finished);

   // The same over an engine that compiles on threads of its own (LLVM
   // AOT): the run is given up, the engine's compile is not touched.
   auto               background = std::make_shared<FakeBackgroundCache>();
   psibase::WasmCache over{psibase::vm::selected(), background};
   over.setSpeculativeCompileWait(std::chrono::milliseconds(1));
   first = over.compileForSpeculativeRun(hash, wasm, {}, 0);
   CHECK(first.start == Start::started);
   CHECK(first.wait == Wait::inFlight);
   second = over.compileForSpeculativeRun(hash, wasm, {}, 0);
   CHECK(second.start == Start::inFlight);
   CHECK(second.wait == Wait::inFlight);
   over.abandonSpeculativeCompiles();
   CHECK(background->compiling);
   CHECK(background->compiles == 1);
   background->compiling = false;
   background->module    = true;
   third = over.compileForSpeculativeRun(hash, wasm, {}, 0);
   CHECK(third.start == Start::ready);
   CHECK(third.wait == Wait::finished);
}

TEST_CASE("A speculative run's limit measures its execution, not the compiles it waits for")
{
   if (!isWasmtime())
      SKIP("observes compiles, which only the wasmtime engine reports");
   using namespace std::chrono;
   const auto compileTime = milliseconds(400);
   const auto limit       = milliseconds(100);
   const auto code        = largeModule(40, 4, 4);

   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   std::atomic<bool> slow{false};
   // An injected compile time, several times the run's limit. The sleep is
   // that time, on the compile's own thread: nothing is ordered by it, and
   // it lasts at least `compileTime` however loaded the machine is.
   fixture.cache.setCompileHook(
       [&](const psibase::Checksum256&)
       {
          if (slow)
             std::this_thread::sleep_for(compileTime);
       });
   auto loop = [&](psibase::TransactionContext& transaction)
   {
      auto request = fixture.action(2);  // the fixture's endless loop
      psibase::ActionTrace result;
      transaction.execCalledAction(0, request, result);
   };
   {
      CodeWriter writer{fixture, psibase::DbMode::speculative()};
      slow = true;
      writer.transaction.setWatchdog(writer.transaction.getBillableTime() + limit);
      const auto billedBefore = writer.transaction.getBillableTime();
      // The run has already waited for the fixture's own service.
      const auto chargedBefore = writer.transaction.startedCompileTime;
      const auto start         = steady_clock::now();
      CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
      const auto wall    = steady_clock::now() - start;
      const auto billed  = writer.transaction.getBillableTime() - billedBefore;
      const auto charged = writer.transaction.startedCompileTime - chargedBefore;
      slow               = false;
      CHECK(writer.stored(psibase::DbId::native, code));
      // The compile took longer than the whole limit and the run is alive.
      CHECK(wall >= compileTime);
      CHECK(billed < limit);
      CHECK_NOTHROW(fixture.called(writer.transaction, fixture.peer));
      // What the node could charge the submitter: the compile, and nothing
      // of it is in what the transaction is billed.
      CHECK(charged >= compileTime);
      CHECK(charged <= wall);
      // Its own execution is still held to the limit.
      CHECK_THROWS_AS(loop(writer.transaction), psibase::TimeoutException);
   }
   // Someone else submits the same code: the module is there, nothing to
   // charge.
   CodeWriter writer{fixture, psibase::DbMode::speculative()};
   CHECK_NOTHROW(writer.put(psibase::DbId::native, code));
   CHECK(writer.compiled() == 0);
   CHECK(writer.transaction.startedCompileTime == nanoseconds(0));
}

#include "VmLimitsTests.inc"

// gofractally/psibase#2311. How many UI events a block may emit is a
// consensus rule, so they are counted whether or not the node keeps them;
// what is kept follows the count exactly, including when a transaction fails.
TEST_CASE("UI events: counted on every node, limited, forgotten with a failed transaction")
{
   using Catch::Matchers::ContainsSubstring;
   const std::vector<char> event(30, 'e');
   const std::vector<char> tiny(1, 't');
   const auto              service = psibase::AccountNumber{"vm-test"};

   for (bool kept : {false, true})
   {
      INFO((kept ? "a node that keeps UI events" : "a node that keeps none"));
      TempDirectory artifacts;
      NativeService fixture{artifacts.path / "modules"};
      auto          hub = std::make_shared<psibase::UiEventHub>();
      // Every event is written, as if a socket were subscribed
      hub->keepAll = true;
      if (kept)
         hub->start(psibase::UiEventHub::Mode::manual);
      fixture.system.uiEvents = hub;
      auto& block             = fixture.block;
      block.maxEvents         = {4, 2};
      block.uiEvents          = hub->open();
      CHECK(!!block.uiEvents == kept);
      auto keptCount = [&] { return block.uiEvents ? block.uiEvents->count() : 0u; };

      // A transaction that succeeds
      {
         psibase::TransactionContext tc{block, fixture.signedTransaction, fixture.trace,
                                        psibase::DbMode::transaction()};
         block.emitEvent(service, psibase::EventKind::ui, event, tc.eventStart);
         block.emitEvent(service, psibase::EventKind::ui, event, tc.eventStart);
      }
      CHECK(block.eventCount[0] == 2);
      CHECK(keptCount() == (kept ? 2u : 0u));

      // One that fails: what it emitted is gone
      try
      {
         psibase::TransactionContext tc{block, fixture.signedTransaction, fixture.trace,
                                        psibase::DbMode::transaction()};
         block.emitEvent(service, psibase::EventKind::ui, event, tc.eventStart);
         CHECK(block.eventCount[0] == 3);
         throw std::runtime_error("failed");
      }
      catch (std::runtime_error&)
      {
      }
      CHECK(block.eventCount[0] == 2);
      CHECK(keptCount() == (kept ? 2u : 0u));

      // The limit, the same either way
      {
         psibase::TransactionContext tc{block, fixture.signedTransaction, fixture.trace,
                                        psibase::DbMode::transaction()};
         block.emitEvent(service, psibase::EventKind::ui, event, tc.eventStart);
         block.emitEvent(service, psibase::EventKind::ui, tiny, tc.eventStart);
         CHECK_THROWS_WITH(block.emitEvent(service, psibase::EventKind::ui, tiny, tc.eventStart),
                           ContainsSubstring("exceeds the events"));
         CHECK(block.eventCount[0] == 4);
         CHECK(keptCount() == (kept ? 4u : 0u));

         // A producer running a transaction from its queue offers it again
         // in a later block instead, if a block could ever hold it.
         block.deferUncompiledCode = true;
         CHECK_THROWS_AS(block.emitEvent(service, psibase::EventKind::ui, tiny, tc.eventStart),
                         psibase::TransactionDeferred);
         CHECK(block.deferral.has_value());
         block.deferral.reset();
      }
      {
         // This one emitted every event of the block itself: no block has
         // room for it.
         psibase::TransactionContext tc{block, fixture.signedTransaction, fixture.trace,
                                        psibase::DbMode::transaction()};
         tc.eventStart = {};
         CHECK_THROWS_WITH(block.emitEvent(service, psibase::EventKind::ui, event, tc.eventStart),
                           ContainsSubstring("exceeds the events"));
         CHECK(!block.deferral.has_value());
         block.deferUncompiledCode = false;
      }

      // History events have a limit of their own (2 here), and a failed
      // transaction gives back what it took of each
      try
      {
         psibase::TransactionContext tc{block, fixture.signedTransaction, fixture.trace,
                                        psibase::DbMode::transaction()};
         block.emitEvent(service, psibase::EventKind::history, tiny, tc.eventStart);
         block.emitEvent(service, psibase::EventKind::history, tiny, tc.eventStart);
         CHECK_THROWS_WITH(
             block.emitEvent(service, psibase::EventKind::history, tiny, tc.eventStart),
             ContainsSubstring("exceeds the events"));
         CHECK(block.eventCount[1] == 2);
         CHECK(keptCount() == (kept ? 6u : 0u));
         throw std::runtime_error("failed");
      }
      catch (std::runtime_error&)
      {
      }
      CHECK(block.eventCount[0] == 4);
      CHECK(block.eventCount[1] == 0);
      CHECK(keptCount() == (kept ? 4u : 0u));

      if (kept)
      {
         // What is in the ring is what was counted, in order: the events
         // of the transactions that failed were taken back
         REQUIRE(block.uiEvents->count() == 4);
         std::vector<std::uint32_t> sizes;
         std::vector<std::uint64_t> callers;
         hub->tap = [&](const psibase::StreamedBlock& part, const psibase::EventStream& stream)
         {
            for (std::size_t i = 0; i + 1 < part.offsets.size(); ++i)
            {
               sizes.push_back(part.offsets[i + 1] - part.offsets[i]);
               std::uint64_t caller;
               std::memcpy(&caller, stream.at(part.pos + part.offsets[i]) + 4, 8);
               callers.push_back(caller);
            }
         };
         hub->stream(*block.uiEvents);
         hub->pump();
         REQUIRE(sizes.size() == 4);
         CHECK(callers[0] == service.value);
         CHECK(sizes[2] == psibase::EventStream::eventRecordSize(30));
         CHECK(sizes[3] == psibase::EventStream::eventRecordSize(1));
      }
      hub->stop();
   }
}

TEST_CASE("UI events: only a transaction may emit, and nothing over the largest event")
{
   for (auto [name, mode, allowed] :
        {std::tuple{"transaction", psibase::DbMode::transaction(), true},
         std::tuple{"speculative", psibase::DbMode::speculative(), true},
         std::tuple{"node-local", psibase::DbMode::callback(), false},
         std::tuple{"query", psibase::DbMode::rpc(), false}})
   {
      INFO(name);
      TempDirectory artifacts;
      NativeService fixture{artifacts.path / "modules"};
      fixture.block.maxEvents = {10, 10};
      CodeWriter              writer{fixture, mode};
      const std::vector<char> event(30, 'e');
      if (allowed)
      {
         CHECK_NOTHROW(writer.host.emitEvent(0, event));
         CHECK(fixture.block.eventCount[0] == 1);
         CHECK_THROWS(writer.host.emitEvent(psibase::numEventKinds, event));
         CHECK_NOTHROW(writer.host.emitEvent(1, event));
         CHECK(fixture.block.eventCount[1] == 1);
         // No well-formed event is larger than this
         CHECK_NOTHROW(writer.host.emitEvent(0, std::vector<char>(psibase::maxUiEventSize)));
         CHECK_THROWS_WITH(writer.host.emitEvent(0, std::vector<char>(psibase::maxUiEventSize + 1)),
                           Catch::Matchers::ContainsSubstring("too large"));
         CHECK(fixture.block.eventCount[0] == 2);
      }
      else
      {
         CHECK_THROWS(writer.host.emitEvent(0, event));
         CHECK(fixture.block.eventCount[0] == 0);
      }
   }
}

// gofractally/psibase#2437 and #2509, doc/consensus/storage-billing.md: what
// kvPut and kvRemove count, read back as a service reads it. A row of n
// bytes (key and value) is n + 12 + n * n / 256 up to 178, n + 136 after.
TEST_CASE("the node counts what a transaction stores and frees", "[storage-billing]")
{
   using psibase::DbId;
   using psibase::StorageUsage;
   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   CodeWriter    writer{fixture};
   auto&         host = writer.host;

   auto usage = [&]
   {
      // (read as a service reads it: into a destination with room to spare)
      const auto bytes = host.kvGetStorageUsage();
      REQUIRE(bytes.size() == 32);
      // Four u64, little endian
      StorageUsage result;
      std::memcpy(&result.objectiveAdded, bytes.data(), 8);
      std::memcpy(&result.objectiveRemoved, bytes.data() + 8, 8);
      std::memcpy(&result.writeOnlyAdded, bytes.data() + 16, 8);
      std::memcpy(&result.writeOnlyRemoved, bytes.data() + 24, 8);
      CHECK(psio::from_pssz<StorageUsage>(bytes) == result);
      return result;
   };
   auto open = [&](DbId db, std::string_view prefix)
   {
      return host.kvOpen(static_cast<uint32_t>(db), prefix,
                         static_cast<uint32_t>(psibase::KvMode::write));
   };
   auto value = [](std::size_t size) { return std::vector<char>(size, 'v'); };

   // What the fixture's own start wrote is not this test's
   const auto base = usage();
   auto since = [&]
   {
      auto now = usage();
      return StorageUsage{now.objectiveAdded - base.objectiveAdded,
                          now.objectiveRemoved - base.objectiveRemoved,
                          now.writeOnlyAdded - base.writeOnlyAdded,
                          now.writeOnlyRemoved - base.writeOnlyRemoved};
   };

   // The prefix of the handle is part of the key: 6 + 4 = 10 bytes
   auto service = open(DbId::service, "prefix");
   // A new small row of 10 + 5 bytes: 15 + 12 + 225 / 256 = 27
   host.kvPut(service, std::string_view{"key1"}, value(5));
   CHECK(since() == StorageUsage{27, 0, 0, 0});
   // Replaced by a larger one that is still on the curve, 10 + 118:
   // 128 + 12 + 16384 / 256 = 204, 177 more. (Under the rule before both
   // were 256 and nothing was counted.)
   host.kvPut(service, std::string_view{"key1"}, value(118));
   CHECK(since() == StorageUsage{204, 0, 0, 0});
   // Grown past the curve: 10 + 500 + 136 = 646, 442 more
   host.kvPut(service, std::string_view{"key1"}, value(500));
   CHECK(since() == StorageUsage{646, 0, 0, 0});
   // Shrunk: 10 + 200 + 136 = 346, 300 less; added does not go down
   host.kvPut(service, std::string_view{"key1"}, value(200));
   CHECK(since() == StorageUsage{646, 300, 0, 0});
   // A row that is not there
   host.kvRemove(service, std::string_view{"none"});
   CHECK(since() == StorageUsage{646, 300, 0, 0});
   // Removed: its cost as it is now
   host.kvRemove(service, std::string_view{"key1"});
   CHECK(since() == StorageUsage{646, 646, 0, 0});
   // An empty key and value: 12
   auto bare = open(DbId::service, "");
   host.kvPut(bare, std::string_view{}, value(0));
   CHECK(since() == StorageUsage{658, 646, 0, 0});

   // The write-only database: every put is a new row, a remove is nothing.
   // 5 + 1000 + 136 = 1141
   auto writeOnly = open(DbId::writeOnly, "");
   host.kvPut(writeOnly, std::string_view{"event"}, value(1000));
   CHECK(since() == StorageUsage{658, 646, 1141, 0});
   host.kvPut(writeOnly, std::string_view{"event"}, value(1000));
   CHECK(since() == StorageUsage{658, 646, 2282, 0});
   host.kvRemove(writeOnly, std::string_view{"event"});
   CHECK(since() == StorageUsage{658, 646, 2282, 0});

   // Only a privileged service may ask
   HostOfATest other{{fixture.block.db,
                                  writer.transaction,
                                  writer.mode,
                                  {.codeNum = fixture.service, .flags = 0},
                                  &writer.context}};
   CHECK_THROWS_WITH(other.kvGetStorageUsage(),
                     Catch::Matchers::ContainsSubstring("kvGetStorageUsage requires privileges"));
}

// gofractally/psibase#2509: the function itself, by the numbers of
// doc/consensus/storage-billing.md. (The twin is storage_cost_tests in
// rust/psibase/src/native_tables.rs.)
TEST_CASE("what a row is billed as is one fixed function of its size", "[storage-billing]")
{
   using psibase::storageCost;
   // It is a constant function
   static_assert(storageCost(28, 100) == 204);
   // The check values
   for (auto [n, cost] : std::initializer_list<std::pair<std::uint64_t, std::uint64_t>>{
            {0, 12},
            {1, 13},
            {16, 29},
            {41, 59},
            {64, 92},
            {128, 204},
            {178, 313},
            {179, 315},
            {1000, 1136}})
   {
      INFO("n = " << n);
      CHECK(storageCost(0, n) == cost);
      CHECK(storageCost(n, 0) == cost);
      CHECK(storageCost(n / 3, n - n / 3) == cost);
   }
   // The end of the curve: two more from 178 to 179, one more after
   CHECK(storageCost(100, 78) == 313);
   CHECK(storageCost(100, 79) == 315);
   CHECK(storageCost(100, 80) == 316);
   // The two cases are one function, n + min(136, 12 + n * n / 256), and
   // one more byte always costs more. The first n that says otherwise:
   std::optional<std::uint64_t> notTheMinimum, notMore;
   for (std::uint64_t n = 0; n < 100'000; ++n)
   {
      const std::uint64_t curve = 12 + n * n / 256;
      if (!notTheMinimum && storageCost(n, 0) != n + (curve < 136 ? curve : 136))
         notTheMinimum = n;
      if (!notMore && storageCost(n + 1, 0) <= storageCost(n, 0))
         notMore = n;
   }
   CHECK(notTheMinimum == std::nullopt);
   CHECK(notMore == std::nullopt);
   // Sums that do not fit 64 bits stay at the most: the two sizes, and
   // n + 136
   const auto most = std::numeric_limits<std::uint64_t>::max();
   CHECK(storageCost(std::uint64_t{1} << 32, 0) == (std::uint64_t{1} << 32) + 136);
   CHECK(storageCost(most - 137, 0) == most - 1);
   CHECK(storageCost(most - 136, 0) == most);
   CHECK(storageCost(most - 135, 0) == most);
   CHECK(storageCost(most, 0) == most);
   CHECK(storageCost(most, 1) == most);
   CHECK(storageCost(1, most) == most);
   CHECK(storageCost(std::uint64_t{1} << 63, std::uint64_t{1} << 63) == most);
   CHECK(storageCost(most, most) == most);
}

namespace
{
   rapidjson::Document storageBillingVectors()
   {
      std::ifstream in(PSIBASE_STORAGE_BILLING_VECTORS, std::ios::binary);
      REQUIRE(in);
      std::string         text{std::istreambuf_iterator<char>(in), {}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }
   std::vector<char> unhexChars(const rapidjson::Value& v)
   {
      auto              digit = [](char c) { return c <= '9' ? c - '0' : c - 'a' + 10; };
      std::string_view  text{v.GetString(), v.GetStringLength()};
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(digit(text[i]) * 16 + digit(text[i + 1])));
      return result;
   }
   // A number of the vectors, exactly: they go up to 2^64 - 1, and one
   // that was read as floating point is not a number of the file.
   std::uint64_t exactU64(const rapidjson::Value& v)
   {
      REQUIRE(v.IsUint64());
      return v.GetUint64();
   }
   psibase::StorageUsage usageOf(const rapidjson::Value& v)
   {
      return {v["objectiveAdded"].GetUint64(), v["objectiveRemoved"].GetUint64(),
              v["writeOnlyAdded"].GetUint64(), v["writeOnlyRemoved"].GetUint64()};
   }
   psibase::StorageUsage storageUsage(HostOfATest& host)
   {
      const auto bytes = host.kvGetStorageUsage();
      REQUIRE(bytes.size() == 32);
      return psio::from_pssz<psibase::StorageUsage>(bytes);
   }
}  // namespace

// The vectors the Rust node runs too (psinode-native,
// storage_usage_is_as_the_vectors_say).
TEST_CASE("storage billing vectors: sequences", "[storage-billing]")
{
   using psibase::DbId;
   auto        doc       = storageBillingVectors();
   const auto& sequences = doc["sequences"];
   // Every case of the file: the thirty of the rule before with the new
   // counts, and eight at the end of the curve. No case has numbers of
   // its own any more: the chain's configuration is not read.
   REQUIRE(sequences.Size() >= 38);
   std::uint64_t number = 0;
   for (const auto& sequence : sequences.GetArray())
   {
      INFO(sequence["name"].GetString());
      TempDirectory artifacts;
      NativeService fixture{artifacts.path / "modules"};
      // Each case has keys of its own: the handle's prefix is 8 bytes, the
      // rest of the key is the row's name, filled up to keyLen.
      ++number;
      char prefix[8];
      std::memcpy(prefix, &number, 8);
      auto apply = [&](CodeWriter& writer, const rapidjson::Value& writes)
      {
         auto& host    = writer.host;
         auto  service = host.kvOpen(static_cast<uint32_t>(DbId::service), prefix,
                                     static_cast<uint32_t>(psibase::KvMode::readWrite));
         auto  events  = host.kvOpen(static_cast<uint32_t>(DbId::writeOnly), prefix,
                                     static_cast<uint32_t>(psibase::KvMode::write));
         for (const auto& write : writes.GetArray())
         {
            std::string_view db{write["db"].GetString()};
            REQUIRE((db == "service" || db == "writeOnly"));
            auto        handle = db == "service" ? service : events;
            std::string key{write["row"].GetString()};
            auto        keyLen = write["keyLen"].GetUint();
            REQUIRE(keyLen >= 8 + key.size());
            key.resize(keyLen - 8, '.');
            std::string_view op{write["op"].GetString()};
            if (op == "put")
               host.kvPut(handle, key, std::vector<char>(write["valueLen"].GetUint(), 'v'));
            else
            {
               REQUIRE(op == "remove");
               host.kvRemove(handle, key);
            }
         }
      };
      {
         // An earlier execution
         CodeWriter writer{fixture};
         apply(writer, sequence["setup"]);
      }
      CodeWriter writer{fixture};
      // The fixture's own start is not the case's
      auto before = storageUsage(writer.host);
      apply(writer, sequence["ops"]);
      auto after  = storageUsage(writer.host);
      auto expect = usageOf(sequence["expect"]);
      CHECK(after.objectiveAdded - before.objectiveAdded == expect.objectiveAdded);
      CHECK(after.objectiveRemoved - before.objectiveRemoved == expect.objectiveRemoved);
      CHECK(after.writeOnlyAdded - before.writeOnlyAdded == expect.writeOnlyAdded);
      CHECK(after.writeOnlyRemoved - before.writeOnlyRemoved == expect.writeOnlyRemoved);
   }
}

// Every entry of `cost` and of `costOfLengths`: the function, with the sum
// of the two sizes made in three ways. (The Rust node:
// the_storage_cost_is_as_the_vectors_say.)
TEST_CASE("storage billing vectors: the cost of a row and the result", "[storage-billing]")
{
   using psibase::storageCost;
   auto doc = storageBillingVectors();
   REQUIRE(!doc.HasMember("config"));
   REQUIRE(doc["cost"].Size() >= 328);
   std::uint64_t dense = 0;
   for (const auto& item : doc["cost"].GetArray())
   {
      const auto n    = exactU64(item["n"]);
      const auto cost = exactU64(item["cost"]);
      INFO("n = " << n);
      CHECK(storageCost(0, n) == cost);
      CHECK(storageCost(n, 0) == cost);
      CHECK(storageCost(n / 2, n - n / 2) == cost);
      // The file has every n of the curve and past it, with none left out
      if (n <= 300)
         CHECK(n == dense++);
   }
   CHECK(dense == 301);
   REQUIRE(doc["costOfLengths"].Size() >= 23);
   for (const auto& item : doc["costOfLengths"].GetArray())
   {
      const auto keyLen   = exactU64(item["keyLen"]);
      const auto valueLen = exactU64(item["valueLen"]);
      INFO("keyLen = " << keyLen << ", valueLen = " << valueLen);
      CHECK(storageCost(keyLen, valueLen) == exactU64(item["cost"]));
   }
   REQUIRE(doc["usage"].Size() >= 4);
   for (const auto& item : doc["usage"].GetArray())
   {
      auto bytes = unhexChars(item["bytes"]);
      CHECK(bytes.size() == 32);
      CHECK(psio::to_pssz(usageOf(item)) == bytes);
      CHECK(psio::from_pssz<psibase::StorageUsage>(bytes) == usageOf(item));
   }
}

// Every n of `cost` that a row can have on a chain with the default limits,
// written through the node: a new row adds cost(n), the same row removed
// takes cost(n) off, and the write-only database adds it. So the function
// the node counts with is the one the vectors give, for each of them, and
// not only for the rows of the sequences.
TEST_CASE("storage billing vectors: the node counts a row of every size as the file says",
          "[storage-billing]")
{
   using psibase::DbId;
   auto          doc = storageBillingVectors();
   TempDirectory artifacts;
   NativeService fixture{artifacts.path / "modules"};
   CodeWriter    writer{fixture};
   auto&         host = writer.host;
   // No prefix: the key that is stored is the key that is passed
   auto service   = host.kvOpen(static_cast<uint32_t>(DbId::service), {},
                                static_cast<uint32_t>(psibase::KvMode::readWrite));
   auto writeOnly = host.kvOpen(static_cast<uint32_t>(DbId::writeOnly), {},
                                static_cast<uint32_t>(psibase::KvMode::write));
   const psibase::ConfigRow limits;
   const std::uint64_t      largest = std::uint64_t{limits.maxKeySize} + limits.maxValueSize;
   std::uint64_t            index = 0, counted = 0;
   for (const auto& item : doc["cost"].GetArray())
   {
      const auto n    = exactU64(item["n"]);
      const auto cost = exactU64(item["cost"]);
      ++index;
      if (n > largest)
         continue;
      INFO("n = " << n);
      // The key's share of n changes from entry to entry: 0 to 128 bytes,
      // and the whole key where the value is at its largest
      auto keyLen = std::min<std::uint64_t>(n, index % (limits.maxKeySize + 1));
      if (n - keyLen > limits.maxValueSize)
         keyLen = n - limits.maxValueSize;
      const std::string       key(keyLen, 'k');
      const std::vector<char> value(n - keyLen, 'v');
      const auto              before = storageUsage(host);
      host.kvPut(service, key, value);
      const auto put = storageUsage(host);
      host.kvRemove(service, key);
      const auto removed = storageUsage(host);
      host.kvPut(writeOnly, key, value);
      const auto after = storageUsage(host);
      CHECK(put.objectiveAdded - before.objectiveAdded == cost);
      CHECK(put.objectiveRemoved == before.objectiveRemoved);
      CHECK(removed.objectiveRemoved - put.objectiveRemoved == cost);
      CHECK(removed.objectiveAdded == put.objectiveAdded);
      CHECK(after.writeOnlyAdded - removed.writeOnlyAdded == cost);
      CHECK(after.writeOnlyRemoved == 0);
      ++counted;
   }
   // 0 to 300, and the eleven above them that fit a row of the default
   // limits (up to 8 MiB)
   CHECK(counted == 312);
}

// A row of code the chain runs (vmType 0), put by a service inside a
// transaction on a chain that has its status row (any block after the
// first). Admission reads that row between the reading of the row that
// is replaced and the count, so the count has to hold what it read.
//
// The count is the rule's (doc/consensus/claims.md, section 5), worked
// out here by hand: the key is 37 bytes, the module 438, so the row
// counts as 37 + 4 * 438 = 1789 bytes, and past the curve a row of n
// bytes costs n + 136 (vectors/stored-code.json, "a module of 1000
// bytes": 37 + 4000 + 136 = 4173). 1789 + 136 = 1925.
TEST_CASE("stored code: a row put through a transaction is counted once, and not when removed",
          "[stored-code]")
{
   using psibase::DbId;
   // (a module the chain admits that is not the fixture's own code)
   auto module = psizam::read_wasm(PSIBASE_PSIZAM_SERVICE_WASM);
   module.insert(module.end(), {0, 5, 4, 'c', 'o', 'd', 'e'});  // a custom section
   REQUIRE(module.size() == 438);
   const std::uint64_t counted = 1925;
   const auto          row     = CodeWriter::row(module);
   REQUIRE(row.vmType == 0);
   REQUIRE(row.inflatedSize == 438);
   const auto key   = psio::encode(psio::key{}, row.key());
   const auto value = psio::to_pssz(row);
   REQUIRE(key.size() == 37);
   // (counted by the size it states: its own length would count less)
   REQUIRE(4 * std::uint64_t{row.inflatedSize} > value.size());

   NativeService fixture;
   {
      psibase::StatusRow status;
      fixture.block.db.kvPut(status.db, status.key(), status);
   }
   CodeWriter writer{fixture};
   auto&      host   = writer.host;
   auto       handle = host.kvOpen(static_cast<uint32_t>(DbId::native), {},
                                   static_cast<uint32_t>(psibase::KvMode::readWrite));
   const auto before = storageUsage(host);
   host.kvPut(handle, key, value);
   const auto first = storageUsage(host);
   CHECK(first.objectiveAdded - before.objectiveAdded == counted);
   CHECK(first.objectiveRemoved == before.objectiveRemoved);
   // the same row again: nothing more
   host.kvPut(handle, key, value);
   const auto again = storageUsage(host);
   CHECK(again.objectiveAdded == first.objectiveAdded);
   CHECK(again.objectiveRemoved == first.objectiveRemoved);
   // removed: nothing is counted
   host.kvRemove(handle, key);
   const auto removed = storageUsage(host);
   CHECK(removed.objectiveAdded == again.objectiveAdded);
   CHECK(removed.objectiveRemoved == again.objectiveRemoved);
   // and it is gone: written after that, it is counted again
   host.kvPut(handle, key, value);
   const auto after = storageUsage(host);
   CHECK(after.objectiveAdded - removed.objectiveAdded == counted);
   CHECK(after.objectiveRemoved == removed.objectiveRemoved);
}

namespace
{
   // ConfigRow as it was under the rule before gofractally/psibase#2509:
   // today's members, and after them the two optional numbers of
   // gofractally/psibase#2437.
   struct ConfigRowWithStorageNumbers
   {
      uint32_t                maxKeySize       = 128;
      uint32_t                maxValueSize     = 8 << 20;
      uint32_t                maxBlockSize     = 4 << 20;
      uint32_t                maxUiEvents      = 8192;
      uint32_t                maxHistoryEvents = 57344;
      std::optional<uint32_t> maxCallDepth;
      std::optional<uint32_t> maxServicesPerTransaction;
      std::optional<uint32_t> storageRowOverhead;
      std::optional<uint32_t> storageMinObject;
      PSIO_REFLECT(ConfigRowWithStorageNumbers,
                   maxKeySize,
                   maxValueSize,
                   maxBlockSize,
                   maxUiEvents,
                   maxHistoryEvents,
                   maxCallDepth,
                   maxServicesPerTransaction,
                   storageRowOverhead,
                   storageMinObject)
   };
   std::string hexOf(std::span<const char> bytes)
   {
      std::string result;
      for (unsigned char c : bytes)
      {
         result += "0123456789abcdef"[c >> 4];
         result += "0123456789abcdef"[c & 15];
      }
      return result;
   }
}  // namespace

// gofractally/psibase#2509, doc/consensus/storage-billing.md "What is gone":
// ConfigRow has no storageRowOverhead and no storageMinObject. A row that
// still carries one of them is not converted by anything. It is refused
// where a row is written, by the check of the row's form, and where it is
// already in the store it is read with that member skipped and THE REST OF
// THE ROW IS USED: an execution that starts on it has the stored limits.
// The bytes are those the row of the rule before packed to (the same bytes
// are in the Rust node's test).
TEST_CASE("a config row with a storage number of the rule before: refused when written, "
          "read without it",
          "[storage-billing]")
{
   using psibase::ConfigRow;
   struct Case
   {
      const char*                 name;
      ConfigRowWithStorageNumbers before;
      const char*                 pssz;
   };
   const Case cases[] = {
       {"storageRowOverhead alone",
        {.storageRowOverhead = 64},
        "178000000000008000000040000020000000e0000017171740000000"},
       {"storageMinObject alone",
        {.storageMinObject = 256},
        "188000000000008000000040000020000000e000001818181800010000"},
       {"both, at what they were when not set",
        {.storageRowOverhead = 128, .storageMinObject = 128},
        "188000000000008000000040000020000000e000001818181c8000000080000000"},
       {"every member set",
        {1, 2, 3, 4, 5, 9, 17, 1000, 500},
        "180100000002000000030000000400000005000000181c20240900000011000000e8030000f4010000"},
   };
   for (const auto& item : cases)
   {
      INFO(item.name);
      const auto bytes = psio::to_pssz(item.before);
      CHECK(hexOf(bytes) == item.pssz);
      // What the row is without the two numbers
      const ConfigRow without{item.before.maxKeySize,
                              item.before.maxValueSize,
                              item.before.maxBlockSize,
                              item.before.maxUiEvents,
                              item.before.maxHistoryEvents,
                              item.before.maxCallDepth,
                              item.before.maxServicesPerTransaction};
      CHECK(psio::to_pssz(without) != bytes);
      CHECK(psio::validate_strict<ConfigRow>(psio::pssz{}, psio::to_pssz(without)).ok());

      // Its form: not a ConfigRow, by the check the node makes of a row
      // that is written
      CHECK(!psio::validate_strict<ConfigRow>(psio::pssz{}, bytes).ok());

      TempDirectory artifacts;
      NativeService fixture{artifacts.path / "modules"};
      const auto    mode = psibase::DbMode::transaction();
      const auto    key  = psio::encode(psio::key{}, ConfigRow::key());
      {
         psibase::TransactionContext transaction{fixture.block, fixture.signedTransaction,
                                                 fixture.trace, mode};
         auto                        action = fixture.action();
         psibase::ActionTrace        trace;
         psibase::ActionContext      context{transaction, action, trace};
         HostOfATest    host{{fixture.block.db,
                                          transaction,
                                          mode,
                                          {.codeNum = fixture.service,
                                           .flags   = psibase::CodeRow::isPrivileged},
                                          &context}};
         auto handle = host.kvOpen(static_cast<uint32_t>(psibase::DbId::native), {},
                                   static_cast<uint32_t>(psibase::KvMode::write));
         // Written by a service: refused, by the check of the row's form
         CHECK_THROWS_WITH(host.kvPut(handle, key, bytes),
                           Catch::Matchers::ContainsSubstring("ConfigRow has invalid format"));
      }
      // Written as a row of a state delta: the same check, the same text
      CHECK_THROWS_WITH(psibase::verifyNativeRowOfDelta(key, bytes),
                        Catch::Matchers::ContainsSubstring("ConfigRow has invalid format"));
      // The row without the two numbers passes that check of its form.
      // (The last case's other members are not ones a chain may have: its
      // row is refused for its form although its maxBlockSize is refused
      // too, and without the numbers it is refused for that.)
      if (item.before.maxBlockSize >= 1024)
         CHECK_NOTHROW(psibase::verifyNativeRowOfDelta(key, psio::to_pssz(without)));
      else
         CHECK_THROWS_WITH(psibase::verifyNativeRowOfDelta(key, psio::to_pssz(without)),
                           Catch::Matchers::ContainsSubstring("maxBlockSize too small"));

      // Already in the store: read as every execution reads its
      // configuration, the two numbers skipped and the rest as it is
      fixture.block.db.kvPutRaw(ConfigRow::db, key, bytes);
      const auto read = fixture.block.db.kvGetOrDefault<ConfigRow>(ConfigRow::db, ConfigRow::key());
      CHECK(psio::to_pssz(read) == psio::to_pssz(without));
      CHECK(read.maxKeySize == item.before.maxKeySize);
      CHECK(read.maxHistoryEvents == item.before.maxHistoryEvents);
      CHECK(read.maxCallDepth == item.before.maxCallDepth);
      CHECK(read.maxServicesPerTransaction == item.before.maxServicesPerTransaction);

      // And the rest of the row is USED. An execution that starts on that
      // store has the stored limits as its configuration (a stored
      // maxCallDepth is its limit on calls), and a write in it is held to
      // the stored maxKeySize.
      psibase::TransactionContext later{fixture.block, fixture.signedTransaction, fixture.trace,
                                        mode};
      CHECK_NOTHROW(fixture.run(later));
      CHECK(psio::to_pssz(later.config) == psio::to_pssz(without));
      CHECK(later.config.callDepthLimit() ==
            item.before.maxCallDepth.value_or(ConfigRow::callDepthCeiling));
      CHECK(later.config.servicesLimit() == item.before.maxServicesPerTransaction.value_or(
                                                ConfigRow::defaultServicesPerTransaction));
      auto                     action = fixture.action();
      psibase::ActionTrace     trace;
      psibase::ActionContext   context{later, action, trace};
      HostOfATest host{{fixture.block.db,
                                    later,
                                    mode,
                                    {.codeNum = fixture.service,
                                     .flags   = psibase::CodeRow::isPrivileged},
                                    &context}};
      auto service = host.kvOpen(static_cast<uint32_t>(psibase::DbId::service), {},
                                 static_cast<uint32_t>(psibase::KvMode::write));
      // A key of two bytes: over the last case's stored maxKeySize (1),
      // under the others' (128)
      if (item.before.maxKeySize < 2)
         CHECK_THROWS_WITH(host.kvPut(service, std::string_view{"ab"}, std::vector<char>{}),
                           Catch::Matchers::ContainsSubstring("key is too big"));
      else
         CHECK_NOTHROW(host.kvPut(service, std::string_view{"ab"}, std::vector<char>{}));
   }

   // A row of the rule before that set neither is the row of today, byte
   // for byte: nothing tells them apart, and it is taken.
   CHECK(psio::to_pssz(ConfigRowWithStorageNumbers{}) == psio::to_pssz(ConfigRow{}));
   CHECK(hexOf(psio::to_pssz(ConfigRow{})) == "148000000000008000000040000020000000e00000");
   CHECK(psio::to_pssz(ConfigRowWithStorageNumbers{1, 2, 3, 4, 5, 9, 17}) ==
         psio::to_pssz(ConfigRow{1, 2, 3, 4, 5, 9, 17}));
}
