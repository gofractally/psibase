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

#include <psibase/PsizamPolicy.hpp>
#include <psibase/WasmtimeHost.hpp>
#include <psibase/block.hpp>

#include <cstdint>
#include <fstream>
#include <map>
#include <optional>
#include <set>
#include <span>
#include <string>
#include <vector>

namespace wt = psizam::wasmtime;

namespace
{
   struct Host
   {
   };

   struct Vector
   {
      std::string                  name;
      std::string                  hex;
      std::string                  entry;
      std::uint32_t                argument = 0;
      std::uint64_t                gas      = 0;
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
         Vector v{f[0], f[1], f[2], static_cast<std::uint32_t>(std::stoul(f[3])),
                  std::stoull(f[4]), std::nullopt};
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

   const auto                        runtime = engine(true);
   std::map<std::string, wt::module> modules;
   std::set<std::string>             names;
   std::size_t                       ends = 0, endsShort = 0, outOfGas = 0, overflows = 0;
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
   CHECK(names.size() == 19);
   CHECK(modules.size() == 19);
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
