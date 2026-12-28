// The engine's gas, held to the vectors both nodes run:
// rust/node/psizam/tests/engine-data/gas-vectors.txt, written by the Rust
// node's test gas_vectors (rust/node/psizam/src/engine/config.rs). The
// definition is in rust/node/psinode-native/INDEX-THREADS.md, "Gas is the
// engine's count of operators".
//
// One vector a line, fields separated by a tab: a name, the module in
// hexadecimal, the export to call (one i32 parameter, one i32 result), its
// argument, the gas given, `ends` or `fails`, and the gas left when it ends.
// The lines named `stack-depth...` are of the stack, not of gas: the argument
// is the depth of a recursion, the gas is ample, and `fails` is a stack
// overflow. An instance has a stack of 1,048,576 bytes.

#include <catch2/catch_all.hpp>

#include <psibase/BlockContext.hpp>
#include <psibase/NativeAotCache.hpp>
#include <psibase/Prover.hpp>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/Socket.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/WasmtimeHost.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/block.hpp>
#include <psibase/serviceEntry.hpp>
#include <psio/pssz.hpp>
#include <psizam/utils.hpp>

#include <algorithm>
#include <cstdint>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <span>
#include <string>
#include <vector>

#include "TempDirectory.hpp"

namespace wt = psizam::wasmtime;

namespace
{
   struct Host
   {
   };

   struct Vector
   {
      std::string   name;
      std::string   hex;
      std::string   entry;
      std::uint32_t argument = 0;
      std::uint64_t gas      = 0;
      // The gas left, if the call ends
      std::optional<std::uint64_t> left;
   };

   std::vector<std::string> fields(const std::string& line)
   {
      std::vector<std::string> result{""};
      for (char c : line)
         if (c == '\t')
            result.emplace_back();
         else
            result.back() += c;
      return result;
   }

   std::vector<Vector> vectors()
   {
      std::ifstream file(PSIBASE_GAS_VECTORS);
      REQUIRE(file);
      std::vector<Vector> result;
      for (std::string line; std::getline(file, line);)
      {
         INFO(line);
         auto f = fields(line);
         REQUIRE(f.size() == 7);
         Vector v{f[0],
                  f[1],
                  f[2],
                  static_cast<std::uint32_t>(std::stoul(f[3])),
                  std::stoull(f[4]),
                  std::nullopt};
         if (f[5] == "ends")
            v.left = std::stoull(f[6]);
         else
         {
            REQUIRE(f[5] == "fails");
            REQUIRE(f[6].empty());
         }
         result.push_back(std::move(v));
      }
      return result;
   }

   std::vector<std::uint8_t> bytes(const std::string& hex)
   {
      REQUIRE(hex.size() % 2 == 0);
      std::vector<std::uint8_t> result;
      for (std::size_t i = 0; i < hex.size(); i += 2)
         result.push_back(static_cast<std::uint8_t>(std::stoul(hex.substr(i, 2), nullptr, 16)));
      return result;
   }

   // An engine as the node makes one for what runs under a gas limit, or,
   // not metered, for everything else
   wt::runtime<Host> engine(bool metered)
   {
      return wt::runtime<Host>{psibase::vm_wasmtime::serviceEngineOptions(
          wt::float_profile::performance, false, true, metered)};
   }

   // The module as the node compiles a service: admitted under the default
   // limits of a chain, with the stack cost of each function
   wt::module compile(const wt::runtime<Host>& runtime, const std::string& hex)
   {
      const auto wasm  = bytes(hex);
      const auto costs = psibase::admitNativeModule(wasm, psibase::VMOptions{});
      return runtime.compile_metered(wasm, costs);
   }

   const wt::instance_limits limits{
       .max_memory_bytes   = std::uint64_t(psibase::VMOptions{}.max_pages) * 65536,
       .max_table_elements = psibase::VMOptions{}.max_table_elements,
   };
   constexpr std::uint32_t stackBytes = 1 << 20;

   struct Outcome
   {
      // What is left, if the call ended
      std::optional<std::uint64_t> left;
      // How it failed, if it did
      std::optional<wt::trap_kind> trap;
   };

   // (a new instance each time: a call that failed leaves its memory as it
   // was)
   Outcome run(const wt::runtime<Host>& runtime, const wt::module& module, const Vector& v)
   {
      Host               host;
      wt::instance<Host> instance{runtime, module, host, limits};
      instance.set_stack_remaining(stackBytes);
      instance.set_fuel(v.gas);
      try
      {
         instance.call<std::uint32_t, std::uint32_t>(v.entry, v.argument);
      }
      catch (const wt::trap& trap)
      {
         return {std::nullopt, trap.kind};
      }
      return {instance.fuel(), std::nullopt};
   }
}  // namespace

TEST_CASE("The engine's gas is what the vectors of both nodes say", "[gas]")
{
   const auto all = vectors();
   // (what INDEX-THREADS.md says the file holds: a file cut short, or one
   // with vectors this test has never seen, is not passed over)
   CHECK(all.size() == 326);

   const auto                           runtime = engine(true);
   std::map<std::string, wt::module>    modules;
   std::set<std::string>                names;
   std::size_t                          ends = 0, endsShort = 0, outOfGas = 0, overflows = 0;
   std::map<std::string, std::uint64_t> uses;
   for (const auto& v : all)
   {
      INFO(v.name << " " << v.entry << "(" << v.argument << ") with " << v.gas);
      names.insert(v.name);
      auto module = modules.find(v.hex);
      if (module == modules.end())
         module = modules.emplace(v.hex, compile(runtime, v.hex)).first;
      const auto outcome = run(runtime, module->second, v);
      const bool stack   = v.name.starts_with("stack-depth");
      if (v.left)
      {
         CHECK(!outcome.trap);
         CHECK(outcome.left == v.left);
         ++ends;
         if (*v.left == 0)
            ++endsShort;
      }
      else if (stack)
      {
         // Too deep: the stack, whatever gas there is
         CHECK(outcome.trap == wt::trap_kind::stack_overflow);
         ++overflows;
      }
      else if (v.name.starts_with("trap-"))
      {
         // A call that traps fails with any gas: out of gas before the
         // trap, the trap after
         CHECK(outcome.trap.has_value());
      }
      else
      {
         CHECK(outcome.trap == wt::trap_kind::out_of_fuel);
         ++outOfGas;
      }
      // The same again: nothing of the first run is in the second
      const auto again = run(runtime, module->second, v);
      CHECK(again.left == outcome.left);
      CHECK(again.trap == outcome.trap);
   }
   // (19 named in the file; `grow` and `grow-refused` are one module)
   CHECK(names.size() == 19);
   CHECK(modules.size() == 18);
   // The vectors do pin the edge: some calls end with less than they use
   // (none left), some fail for want of gas, and some for want of stack
   CHECK(ends > 0);
   CHECK(endsShort > 7);
   CHECK(outOfGas > 0);
   CHECK(overflows > 0);
}

TEST_CASE("An engine that is not asked to counts no gas, and its code is other code", "[gas]")
{
   const auto all     = vectors();
   const auto metered = engine(true);
   const auto plain   = engine(false);
   // The loop of the vectors, given less than it uses
   const auto loop = std::ranges::find_if(
       all, [](const Vector& v) { return v.name == "loop" && !v.left && v.gas > 0; });
   REQUIRE(loop != all.end());
   const auto counted   = compile(metered, loop->hex);
   const auto uncounted = compile(plain, loop->hex);
   CHECK(run(metered, counted, *loop).trap == wt::trap_kind::out_of_fuel);
   // Not counted: it ends, and there is no gas to read
   {
      Host               host;
      wt::instance<Host> instance{plain, uncounted, host, limits};
      instance.set_stack_remaining(stackBytes);
      CHECK(instance.fuel() == std::nullopt);
      instance.set_fuel(loop->gas);
      CHECK_NOTHROW(instance.call<std::uint32_t, std::uint32_t>(loop->entry, loop->argument));
      CHECK(instance.fuel() == std::nullopt);
   }
   // An engine loads only the code of an engine that counts as it does
   const auto countedArtifact   = counted.serialize();
   const auto uncountedArtifact = uncounted.serialize();
   CHECK(countedArtifact != uncountedArtifact);
   CHECK_THROWS_AS(plain.load(countedArtifact), wt::error);
   CHECK_THROWS_AS(metered.load(uncountedArtifact), wt::error);
   CHECK(run(metered, metered.load(countedArtifact), *loop).trap == wt::trap_kind::out_of_fuel);
}

// The node: a service entered through a cache that counts gas has the gas of
// its TransactionContext (TransactionContext::fuel) and no more.
namespace
{
   using namespace psibase;

   struct NullProver : Prover
   {
      std::vector<char> prove(std::span<const char>, const Claim&) const override { return {}; }
      bool              remove(const Claim&) override { return false; }
      void              get(std::vector<HeldKey>&) const override {}
      void              get(std::vector<ClaimKey>&) const override {}
   };

   // What the fixture service does (psizam-debug-service.wat, the service of
   // the service-debugging tests): the byte after "####" in an action
   constexpr char writesARow      = 1;
   constexpr char loopsWithoutEnd = 5;
   // (sends the action the test wrote into it, then writes a row)
   constexpr char callsThenWrites = 14;

   // A chain whose transaction service is the fixture, in a node whose
   // services run through a cache that counts gas, or through one that does
   // not. The genesis block installs the service; a block is open after it.
   struct Chain
   {
      TempDirectory               directory;
      SharedDatabase              database{directory.path / "db",
                                           {64ull << 20, 64ull << 20, 64ull << 20, 64ull << 20}};
      WasmCache                   cache;
      SystemContext               system{database,
                           cache,
                                         {},
                           std::make_shared<WatchdogManager>(),
                           std::make_shared<Sockets>(database)};
      WriterPtr                   writer = database.createWriter();
      std::optional<BlockContext> block;

      // `callsItself`: the action the fixture sends (callsThenWrites) is one
      // for the fixture itself, a row written. The node then enters the
      // service again while its first call waits in the host function.
      explicit Chain(bool                         metered,
                     const std::filesystem::path& artifacts   = {},
                     bool                         callsItself = false)
          : cache(metered ? WasmCache::metered(16,
                                               artifacts.empty()
                                                   ? nullptr
                                                   : std::make_shared<NativeAotCache>(artifacts))
                          : WasmCache(16, artifacts))
      {
         auto code = psizam::read_wasm(PSIBASE_PSIZAM_DEBUG_SERVICE_WASM);
         if (callsItself)
         {
            // (the sender, the service and six bytes of arguments, 24 bytes
            // where the fixture has its marker)
            const std::string_view marker = "DEBUG_PEER_WRITE_ACTION";
            const auto             self   = transactionServiceNum.value;
            const char             arguments[6] = {'#', '#', '#', '#', writesARow, 'q'};
            auto slot = std::search(code.begin(), code.end(), marker.begin(), marker.end());
            REQUIRE(slot != code.end());
            REQUIRE(code.end() - slot >= 24);
            std::fill_n(slot, 24, 0);
            std::memcpy(std::addressof(*slot), &self, sizeof(self));
            std::memcpy(std::addressof(*(slot + 8)), &self, sizeof(self));
            std::memcpy(std::addressof(*(slot + 16)), arguments, sizeof(arguments));
         }
         GenesisActionData genesis;
         // (a debug chain: the fixture service imports writeConsole)
         genesis.debug = true;
         genesis.services.push_back(
             genesisServiceOfModule(transactionServiceNum, CodeRow::isPrivileged, 0, code));
         startBlock();
         Transaction transaction;
         transaction.actions.push_back(Action{.rawData = psio::to_pssz(genesis)});
         SignedTransaction signedTransaction;
         signedTransaction.transaction = psio::shared_pssz<Transaction>{transaction};
         TransactionTrace trace;
         // (no gas is given: a cache that counts runs it all the same)
         block->pushTransaction(std::move(signedTransaction), trace, std::nullopt, true, true);
         REQUIRE(!trace.error);
         auto [revision, id] = block->writeRevision(NullProver{}, Claim{});
         database.setHead(*writer, revision);
         block.reset();
         startBlock();
      }

      void startBlock()
      {
         block.emplace(system, database.getHead(), writer, true);
         block->start();
         block->callStartBlock();
      }

      struct Ran
      {
         // TransactionContext::fuel after the call
         std::optional<std::uint64_t> left;
         // What the call failed with, if it did
         std::optional<std::string> error;
      };

      // One transaction of one action of the fixture, as the node runs a
      // transaction, with `gas` for it (or without any). `before`: bytes in
      // the action before what the fixture looks for in it; it looks byte
      // by byte, so it uses more the more there are.
      Ran run(char mode, char argument, std::optional<std::uint64_t> gas, std::size_t before = 0)
      {
         std::vector<char> data(before, '.');
         data.insert(data.end(), {'#', '#', '#', '#', mode, argument});
         Transaction transaction;
         transaction.actions.push_back(Action{.rawData = std::move(data)});
         SignedTransaction signedTransaction;
         signedTransaction.transaction = psio::shared_pssz<Transaction>{transaction};
         TransactionTrace   trace;
         TransactionContext context{*block, signedTransaction, trace, DbMode::transaction()};
         context.fuel = gas;
         std::optional<std::string> error;
         try
         {
            context.execTransaction();
         }
         catch (const std::exception& e)
         {
            error = e.what();
         }
         return {context.fuel, error};
      }
   };

   const bool registered = []
   {
      ExecutionContext::registerHostFunctions();
      return true;
   }();
}  // namespace

TEST_CASE("A service entered through a cache that counts gas has the gas it is given", "[gas]")
{
   REQUIRE(registered);
   CHECK(WasmCache::metered(16).isMetered());
   CHECK(!WasmCache(16).isMetered());

   Chain chain{true};
   // With gas to spare: what is left is put back
   const std::uint64_t ample = 1'000'000'000;
   const auto          first = chain.run(writesARow, 'a', ample);
   INFO(first.error.value_or(""));
   REQUIRE(!first.error);
   REQUIRE(first.left.has_value());
   REQUIRE(*first.left < ample);
   const auto used = ample - *first.left;
   INFO("the call uses " << used);
   // What this call of the fixture uses, the making of its instance with it
   // (its `start` export is counted). The number is of
   // psizam-debug-service.wasm as it is checked in; every node counts the
   // same. (The fixture looks for its marker byte by byte, 18 operators a
   // byte, in the transaction it is entered with: the number is also of
   // the bytes before the marker. Tapos lost two of them, refBlockSuffix
   // for claimBudget, and the number 36 with them: it was 1354.)
   CHECK(used == 1318);
   {
      // The two bytes back, before the marker: the number it was
      const auto longer = chain.run(writesARow, 'a', ample, 2);
      REQUIRE(!longer.error);
      REQUIRE(longer.left.has_value());
      CHECK(ample - *longer.left == 1354);
   }
   {
      const auto again = chain.run(writesARow, 'a', ample);
      CHECK(!again.error);
      CHECK(again.left == ample - used);
   }
   // The engine looks at the gas left at the head of a loop and the entry
   // of a function, so a call can end with a little less than it uses, and
   // none left (the vectors hold the engine to where). The least this call
   // ends with, from above:
   std::uint64_t least = used;
   while (least > 0 && !chain.run(writesARow, 'b', least - 1).error)
      --least;
   INFO("and ends with " << least << " or more");
   CHECK(least == 1294);
   // From there to what it uses it ends, and none is left
   for (std::uint64_t gas = least; gas <= used; ++gas)
   {
      INFO("with " << gas);
      const auto ran = chain.run(writesARow, 'b', gas);
      CHECK(!ran.error);
      CHECK(ran.left == std::uint64_t{0});
   }
   // One more than it uses is one left
   {
      const auto more = chain.run(writesARow, 'c', used + 1);
      CHECK(!more.error);
      CHECK(more.left == std::uint64_t{1});
   }
   // With less it fails, at every amount, and none is left
   std::optional<std::string> outOfGas;
   for (std::uint64_t gas : {std::uint64_t{0}, std::uint64_t{1}, least / 2, least - 1})
   {
      INFO("with " << gas);
      const auto less = chain.run(writesARow, 'd', gas);
      REQUIRE(less.error.has_value());
      CHECK(less.left == std::uint64_t{0});
      // (one failure, whatever the amount)
      if (!outOfGas)
         outOfGas = less.error;
      CHECK(less.error == outOfGas);
   }
   // A service that never ends ends when its gas is used up: no clock
   {
      const auto loop = chain.run(loopsWithoutEnd, 0, 1'000'000);
      REQUIRE(loop.error.has_value());
      CHECK(loop.left == std::uint64_t{0});
      // (and fails as a call that was given too little)
      CHECK(loop.error == outOfGas);
   }
   // Without gas given, nothing is counted against the call and nothing is
   // put back
   {
      const auto free = chain.run(writesARow, 'e', std::nullopt);
      CHECK(!free.error);
      CHECK(!free.left.has_value());
   }
}

TEST_CASE("Gas is the caller's between two calls of one execution", "[gas]")
{
   REQUIRE(registered);
   Chain chain{true};
   // The node enters the service more than once in one execution, as it
   // does at the start of a block: the instance is made in the first call
   // and is there for the next
   Transaction       none;
   SignedTransaction signedTransaction;
   signedTransaction.transaction = psio::shared_pssz<Transaction>{none};
   TransactionTrace    trace;
   TransactionContext  context{*chain.block, signedTransaction, trace, DbMode::transaction()};
   const Action        action{.service = transactionServiceNum,
                              .rawData = std::vector<char>{'#', '#', '#', '#', writesARow, 'a'}};
   const std::uint64_t ample = 1'000'000'000;
   context.fuel              = ample;
   {
      ActionTrace atrace;
      context.execNonTrxAction(0, action, atrace);
   }
   REQUIRE(context.fuel.has_value());
   const auto afterFirst = *context.fuel;
   REQUIRE(afterFirst < ample);
   // The second call goes on with what the first left
   {
      ActionTrace atrace;
      context.execNonTrxAction(0, action, atrace);
   }
   REQUIRE(context.fuel.has_value());
   const auto afterSecond = *context.fuel;
   REQUIRE(afterSecond < afterFirst);
   // (and uses less: the instance's start is not run again)
   CHECK(afterFirst - afterSecond < ample - afterFirst);
   // What the caller sets between two calls is what the next call has
   context.fuel = afterFirst - afterSecond + 7;
   {
      ActionTrace atrace;
      context.execNonTrxAction(0, action, atrace);
   }
   CHECK(context.fuel == std::uint64_t{7});
   context.fuel = 5;
   {
      ActionTrace atrace;
      CHECK_THROWS(context.execNonTrxAction(0, action, atrace));
   }
   CHECK(context.fuel == std::uint64_t{0});
}

TEST_CASE("A call that comes back into the running service goes on with what is left", "[gas]")
{
   REQUIRE(registered);
   Chain               chain{true, {}, true};
   const std::uint64_t ample = 1'000'000'000;
   auto                used  = [&](char mode, std::size_t before)
   {
      const auto ran = chain.run(mode, 'r', ample, before);
      INFO(ran.error.value_or(""));
      REQUIRE(!ran.error);
      REQUIRE(ran.left.has_value());
      return ample - *ran.left;
   };
   // What bytes before the marker cost an action that calls nothing: all
   // of it is used before the fixture does anything else
   const auto plain = used(writesARow, 0);
   const auto scan  = used(writesARow, 100) - plain;
   INFO("100 bytes to look through use " << scan);
   REQUIRE(scan > 0);
   CHECK(used(writesARow, 1000) - plain == 10 * scan);
   // The action that comes back in. What its first call used before the
   // second is still used when both have ended: an instance given the gas
   // of its TransactionContext again where the call comes back in would
   // have what it had at the start, and the bytes would cost nothing.
   const auto twice = used(callsThenWrites, 0);
   INFO("the call that comes back in uses " << twice);
   CHECK(twice > plain);
   CHECK(used(callsThenWrites, 100) - twice == scan);
   CHECK(used(callsThenWrites, 1000) - twice == 10 * scan);
   // And it is the limit of the two calls together. What the same bytes
   // cost the action that calls nothing is enough for the first call as
   // far as where it calls, and more than the second call uses; it is not
   // enough for both: the execution fails and none is left
   {
      const auto less = chain.run(callsThenWrites, 's', plain + 10 * scan, 1000);
      CHECK(less.error.has_value());
      CHECK(less.left == std::uint64_t{0});
   }
   // (with what both use, it ends)
   {
      const auto enough = chain.run(callsThenWrites, 't', twice + 10 * scan, 1000);
      CHECK(!enough.error);
      CHECK(enough.left == std::uint64_t{0});
   }
}

TEST_CASE("Code that counts gas is stored apart from code that does not", "[gas]")
{
   REQUIRE(registered);
   TempDirectory artifacts;
   std::filesystem::permissions(artifacts.path, std::filesystem::perms::owner_all);
   auto stored = [&]
   {
      return std::distance(std::filesystem::recursive_directory_iterator(artifacts.path),
                           std::filesystem::recursive_directory_iterator());
   };
   const std::uint64_t          ample = 1'000'000'000;
   std::optional<std::uint64_t> left;
   {
      Chain      chain{true, artifacts.path};
      const auto ran = chain.run(writesARow, 'a', ample);
      REQUIRE(!ran.error);
      REQUIRE(ran.left.has_value());
      left = ran.left;
   }
   const auto counted = stored();
   REQUIRE(counted > 0);
   {
      // The same service, the same limits, the same directory: a cache
      // that does not count compiles its own code and keeps it beside the
      // other. It runs as it always did.
      Chain      chain{false, artifacts.path};
      const auto ran = chain.run(writesARow, 'a', 1);
      CHECK(!ran.error);
      CHECK(!ran.left.has_value());
   }
   CHECK(stored() == 2 * counted);
   {
      // And a cache that counts gets the code that counts back
      Chain      chain{true, artifacts.path};
      const auto ran = chain.run(writesARow, 'a', ample);
      CHECK(!ran.error);
      CHECK(ran.left == left);
   }
   CHECK(stored() == 2 * counted);
}

TEST_CASE("A service entered through any other cache is given no gas", "[gas]")
{
   REQUIRE(registered);
   Chain chain{false};
   // Far less than the call uses under a cache that counts: it ends, and
   // there is nothing to put back
   const auto ran = chain.run(writesARow, 'a', 1);
   INFO(ran.error.value_or(""));
   CHECK(!ran.error);
   CHECK(!ran.left.has_value());
}
