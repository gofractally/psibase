// The table of costs of a claim's run, the node's side of it
// (doc/consensus/claims.md, section 7; doc/consensus/claims-build.md, 4.1):
// the engines a claim's code is compiled on are given the table, no other
// engine of the node is given one, and the table is part of the key the node
// keeps compiled code under.
//
// Two recorded files, which the Rust node's engine crate writes from the
// table it gives its engine and from the cases of its own tests
// (rust/node/psizam/src/engine/config.rs):
//
// doc/consensus/vectors/claim-gas-costs.json: the table, WHOLE. `operators`:
// what each operator the engine knows counts, by the engine's name for it,
// in the engine's order. `bySize`: what is counted more for each byte, page
// or element of an operator whose work has a size. (`node`, what the node
// draws from the same gas besides, is no part of the engine's table and is
// not read here.)
//
// doc/consensus/vectors/claim-gas-unit.json: what a run counts by that
// table. Every module exports `run`, a function of one i32 parameter and one
// i32 result. A case is run in the order the Rust node enters a claim's
// code (the node written in C++ makes no run on these engines yet): an
// instance is made, which runs nothing of the module; then it is given its
// gas; then the function its start section names is run, if it has one;
// then its export `start` is called with the i64 1, if it has one; then
// `run` is called with `argument`. `counts`: `gas` is what all of that has
// used when the call ends. `limits`: `given` says for each amount of gas
// whether the call ends and, where it does, what is left. `no_end`: the
// module never ends, and with each amount of `given` it fails with nothing
// left.

#include <catch2/catch_all.hpp>

#include <rapidjson/document.h>
#include <psibase/ExecutionContext.hpp>
#include <psibase/NativeAotCache.hpp>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/VmEngine.hpp>
#include <psibase/WasmtimeHost.hpp>
#include <psibase/block.hpp>
#include <psibase/crypto.hpp>
#include <psizam/utils.hpp>

#include <algorithm>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <span>
#include <stdexcept>
#include <string>
#include <string_view>
#include <tuple>
#include <utility>
#include <vector>

#include "TempDirectory.hpp"

namespace wt = psizam::wasmtime;
using psibase::vm_wasmtime::artifactKeyOf;
using psibase::vm_wasmtime::claimEngineOptions;
using psibase::vm_wasmtime::claimOperatorCosts;
using psibase::vm_wasmtime::costTableDigest;
using psibase::vm_wasmtime::serviceEngineOptions;

namespace
{
   struct Host
   {
   };

   using Json = rapidjson::Value;
   rapidjson::Document fileOf(const char* path)
   {
      std::ifstream in{path, std::ios::binary};
      REQUIRE(in.good());
      const std::string   text{std::istreambuf_iterator<char>{in}, {}};
      rapidjson::Document file;
      file.Parse(text.data(), text.size());
      REQUIRE(!file.HasParseError());
      REQUIRE(file.IsObject());
      return file;
   }
   std::string text(const Json& v)
   {
      REQUIRE(v.IsString());
      return {v.GetString(), v.GetStringLength()};
   }
   std::uint64_t number(const Json& v)
   {
      REQUIRE(v.IsUint64());
      return v.GetUint64();
   }

   // A member of the cost file, as the file has it: each name with its
   // cost, in the file's order
   std::vector<wt::operator_cost> listed(const Json& file, const char* member)
   {
      REQUIRE(file.HasMember(member));
      REQUIRE(file[member].IsObject());
      std::vector<wt::operator_cost> result;
      for (const auto& entry : file[member].GetObject())
      {
         const auto cost = number(entry.value);
         // (an entry of the engine's table is one byte)
         REQUIRE(cost <= 255);
         result.push_back({text(entry.name), static_cast<std::uint8_t>(cost)});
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

   // The module as the node compiles code: admitted under the default
   // limits of a chain, with the stack cost of each function
   wt::module compile(const wt::runtime<Host>& runtime, std::span<const std::uint8_t> wasm)
   {
      const auto costs = psibase::admitNativeModule(wasm, psibase::VMOptions{});
      return runtime.compile_metered(wasm, costs);
   }

   const wt::instance_limits limits{
       .max_memory_bytes   = std::uint64_t(psibase::VMOptions{}.max_pages) * 65536,
       .max_table_elements = psibase::VMOptions{}.max_table_elements,
   };
   constexpr std::uint32_t stackBytes = 1 << 20;

   struct Ran
   {
      bool          ended = false;
      std::uint64_t left  = 0;

      friend bool operator==(const Ran&, const Ran&) = default;
   };

   // One run, in the order a node enters a claim's code. (A new instance
   // each time: a call that failed leaves its memory as it was.)
   Ran run(const wt::runtime<Host>& runtime,
           const wt::module&        module,
           std::uint32_t            argument,
           std::uint64_t            gas)
   {
      Host               host;
      wt::instance<Host> instance{runtime, module, host, limits};
      instance.set_stack_remaining(stackBytes);
      // THE RUST NODE'S ORDER: the instance is made, then given its gas, and
      // only then does anything of the module run. A module entered
      // before it is given its gas would loop for ever in `no_end`.
      instance.set_fuel(gas);
      bool ended = true;
      try
      {
         instance.run_start();
         if (instance.has_entry(wt::entry_point::start))
            instance.enter(wt::entry_point::start, {std::uint64_t{1}});
         instance.call<std::uint32_t, std::uint32_t>("run", argument);
      }
      catch (const wt::trap&)
      {
         ended = false;
      }
      const auto left = instance.fuel();
      REQUIRE(left.has_value());
      return {ended, *left};
   }

   // What a call uses, given far more than it needs
   std::uint64_t used(const wt::runtime<Host>&      runtime,
                      std::span<const std::uint8_t> wasm,
                      std::uint32_t                 argument)
   {
      constexpr std::uint64_t ample = std::uint64_t{1} << 40;
      const auto              ran   = run(runtime, compile(runtime, wasm), argument, ample);
      REQUIRE(ran.ended);
      return ample - ran.left;
   }

   // The engine of a claim's run, as the cases of the unit are run
   wt::runtime<Host> claimEngine()
   {
      return wt::runtime<Host>{claimEngineOptions(wt::float_profile::strict, false, false)};
   }

   // What the rule says an operator counts (claims-build.md, 4.1): 1, or
   // its weight where it has one, and nothing for else and end
   std::uint8_t byTheRule(std::string_view name)
   {
      auto is = [&](std::initializer_list<std::string_view> names)
      { return std::ranges::find(names, name) != names.end(); };
      if (is({"Else", "End"}))
         return 0;
      // every load and every store, of any width and kind
      if (name.find("Load") != name.npos)
         return 16;
      if (name.find("Store") != name.npos)
         return 16;
      if (is({"I32DivS", "I32DivU", "I32RemS", "I32RemU", "I64DivS", "I64DivU", "I64RemS",
              "I64RemU"}))
         return 4;
      if (is({"I32Popcnt", "I64Popcnt"}))
         return 4;
      // every call: by its number, through a table, through a reference;
      // and each as a tail call
      if (is({"Call", "ReturnCall", "CallIndirect", "ReturnCallIndirect", "CallRef",
              "ReturnCallRef"}))
         return 64;
      if (name == "If")
         return 8;
      if (name == "BrIf")
         return 4;
      if (name == "BrTable")
         return 8;
      if (name == "MemoryCopy")
         return 32;
      if (name == "MemoryInit")
         return 8;
      if (name == "TableCopy")
         return 4;
      if (name == "TableInit")
         return 4;
      if (name == "ElemDrop")
         return 8;
      if (name == "TableGrow")
         return 16;
      if (name == "MemoryGrow")
         return 32;
      if (name == "MemoryFill")
         return 128;
      return 1;
   }

   const std::set<std::string_view> freeInTheEnginesTable{"Nop",    "Drop",        "Block", "Loop",
                                                          "Return", "Unreachable", "Else",  "End"};

   // Every setting of an engine of the node: the float profile, service
   // debugging, a pool
   template <typename F>
   void everySetting(F&& f)
   {
      for (auto profile : {wt::float_profile::strict, wt::float_profile::performance})
         for (bool debug : {false, true})
            for (bool pooled : {false, true})
            {
               INFO("profile " << int(profile) << ", debug " << debug << ", pooled " << pooled);
               f(profile, debug, pooled);
            }
   }
}  // namespace

TEST_CASE("The table of costs of a claim's run is the recorded one, whole", "[claim-gas]")
{
   const auto file      = fileOf(PSIBASE_CLAIM_GAS_COST_VECTORS);
   const auto operators = listed(file, "operators");
   const auto bySize    = listed(file, "bySize");
   // (what the file is said to hold: a file cut short, or one with entries
   // this test has never seen, is not passed over)
   REQUIRE(operators.size() == 628);
   REQUIRE(bySize.size() == 16);

   // The runtime a claim's code is compiled on, however it is set: what
   // it says it counts by is the file, each name, each cost, the order
   everySetting(
       [&](wt::float_profile profile, bool debug, bool pooled)
       {
          const wt::runtime<Host> runtime{claimEngineOptions(profile, debug, pooled)};
          const auto              table = runtime.operator_costs();
          REQUIRE(table.has_value());
          REQUIRE(table->operators.size() == operators.size());
          REQUIRE(table->by_size.size() == bySize.size());
          for (std::size_t i = 0; i < operators.size(); ++i)
          {
             INFO("operator " << i << ", " << operators[i].name);
             CHECK(table->operators[i].name == operators[i].name);
             CHECK(unsigned(table->operators[i].cost) == unsigned(operators[i].cost));
          }
          for (std::size_t i = 0; i < bySize.size(); ++i)
          {
             INFO("by size " << i << ", " << bySize[i].name);
             CHECK(table->by_size[i].name == bySize[i].name);
             CHECK(unsigned(table->by_size[i].cost) == unsigned(bySize[i].cost));
          }
       });

   // And the file is the rule: 1 for every operator, or its weight where
   // it has one, nothing for else and end; 1 for each byte or element of
   // a fill, a copy or an init, nothing for a page or an element of a grow
   std::size_t           weighed = 0;
   std::set<std::string> names;
   for (const auto& entry : operators)
   {
      INFO(entry.name);
      CHECK(unsigned(entry.cost) == unsigned(byTheRule(entry.name)));
      if (entry.cost > 1)
         ++weighed;
      CHECK(names.insert(entry.name).second);
   }
   CHECK(weighed == 86);
   for (const auto& entry : bySize)
   {
      INFO(entry.name);
      const bool ofAGrow =
          entry.name == "memory_grow_per_page" || entry.name == "table_grow_per_element";
      CHECK(unsigned(entry.cost) == (ofAGrow ? 0u : 1u));
      CHECK(names.insert(entry.name).second);
   }
}

TEST_CASE("The table is given where a claim's gas is counted and nowhere else", "[claim-gas]")
{
   // The entries the node sets: each name once
   const auto& given = claimOperatorCosts();
   // (the six the engine counts nothing for, the 86 that weigh more, and
   // the two of a grow's size)
   CHECK(given.size() == 6 + 86 + 2);
   std::map<std::string, std::uint8_t> set;
   for (const auto& entry : given)
   {
      INFO(entry.name);
      CHECK(set.emplace(entry.name, entry.cost).second);
   }

   everySetting(
       [&](wt::float_profile profile, bool debug, bool pooled)
       {
          const auto plain  = serviceEngineOptions(profile, debug, pooled, false);
          const auto index  = serviceEngineOptions(profile, debug, pooled, true);
          const auto claims = claimEngineOptions(profile, debug, pooled);
          // No engine but a claim's is told a table
          CHECK(!plain.fuel);
          CHECK(plain.operator_costs.empty());
          CHECK(index.fuel);
          CHECK(index.operator_costs.empty());
          CHECK(claims.fuel);
          CHECK(claims.operator_costs == given);
          // And a claim's engine is an index thread's in all else
          CHECK(claims.features == index.features);
          CHECK(claims.fp == index.fp);
          CHECK(claims.max_wasm_stack == index.max_wasm_stack);
          CHECK(claims.native_stack == index.native_stack);
          CHECK(claims.epoch_interruption == index.epoch_interruption);
          CHECK(claims.memory16 == index.memory16);
          CHECK(claims.pool_instances == index.pool_instances);
          CHECK(claims.pool_table_elements == index.pool_table_elements);
          CHECK(claims.backtrace == index.backtrace);
          CHECK(claims.backtrace_details == index.backtrace_details);
          CHECK(claims.backtrace_max_frames == index.backtrace_max_frames);
          CHECK(claims.debug_info == index.debug_info);
       });

   // What each engine counts by. One that counts nothing has no table.
   const wt::runtime<Host> plain{
       serviceEngineOptions(wt::float_profile::strict, false, false, false)};
   CHECK(!plain.operator_costs().has_value());
   // An index thread's counts by the engine's own, as it did before the
   // node had a table: nothing for nop, drop, block, loop, return,
   // unreachable, else and end, 1 for every other operator, and 1 for each
   // byte, page or element of an operator whose work has a size
   const wt::runtime<Host> index{
       serviceEngineOptions(wt::float_profile::strict, false, false, true)};
   const auto own = index.operator_costs();
   REQUIRE(own.has_value());
   CHECK(own->operators.size() == 628);
   CHECK(own->by_size.size() == 16);
   for (const auto& entry : own->operators)
   {
      INFO(entry.name);
      CHECK(unsigned(entry.cost) == (freeInTheEnginesTable.contains(entry.name) ? 0u : 1u));
   }
   for (const auto& entry : own->by_size)
   {
      INFO(entry.name);
      CHECK(unsigned(entry.cost) == 1u);
   }
   // A claim's counts by the engine's own with the node's entries, and
   // every entry the node names is one the engine has
   const auto table = claimEngine().operator_costs();
   REQUIRE(table.has_value());
   REQUIRE(table->operators.size() == own->operators.size());
   REQUIRE(table->by_size.size() == own->by_size.size());
   auto held = [&](const std::vector<wt::operator_cost>& with,
                   const std::vector<wt::operator_cost>& without)
   {
      for (std::size_t i = 0; i < with.size(); ++i)
      {
         INFO(with[i].name);
         CHECK(with[i].name == without[i].name);
         const auto entry = set.find(with[i].name);
         CHECK(unsigned(with[i].cost) ==
               unsigned(entry != set.end() ? entry->second : without[i].cost));
      }
   };
   held(table->operators, own->operators);
   held(table->by_size, own->by_size);
   CHECK(*table != *own);
}

TEST_CASE("What a claim's run counts is what the recorded cases say", "[claim-gas]")
{
   const auto file = fileOf(PSIBASE_CLAIM_GAS_UNIT_VECTORS);
   REQUIRE(file.HasMember("counts"));
   REQUIRE(file.HasMember("limits"));
   REQUIRE(file.HasMember("no_end"));
   const auto& counts = file["counts"];
   const auto& limit  = file["limits"];
   const auto& noEnd  = file["no_end"];
   REQUIRE(counts.IsArray());
   REQUIRE(limit.IsArray());
   REQUIRE(noEnd.IsArray());
   // (47 modules: a file cut short is not passed over)
   REQUIRE(counts.Size() == 40);
   REQUIRE(limit.Size() == 4);
   REQUIRE(noEnd.Size() == 3);

   const auto runtime = claimEngine();

   SECTION("each case of `counts` has used the file's gas when it ends")
   {
      for (const auto& c : counts.GetArray())
      {
         INFO(text(c["name"]));
         CHECK(used(runtime, bytes(text(c["module"])),
                    static_cast<std::uint32_t>(number(c["argument"]))) == number(c["gas"]));
      }
   }

   SECTION("the count does not hang on how the engine is set")
   {
      everySetting(
          [&](wt::float_profile profile, bool debug, bool pooled)
          {
             const wt::runtime<Host> set{claimEngineOptions(profile, debug, pooled)};
             for (const auto& c : counts.GetArray())
             {
                INFO(text(c["name"]));
                CHECK(used(set, bytes(text(c["module"])),
                           static_cast<std::uint32_t>(number(c["argument"]))) == number(c["gas"]));
             }
          });
   }

   SECTION("seven of the modules, by the engine's own table")
   {
      // The gas of the index threads and not a claim's: nothing for nop,
      // drop, block, loop and return, and no weight
      const wt::runtime<Host> index{
          serviceEngineOptions(wt::float_profile::strict, false, false, true)};
      const std::vector<std::pair<std::string, std::uint64_t>> byTheEnginesTable{
          {"one operator", 1 + 1},
          {"nop, drop and block are operators", 1 + 2},
          {"return", 1 + 1},
          {"a function that begins to run is one more", 1 + 3 + 3 + 1},
          {"a loop of 100 turns", 1 + 900 + 4 + 1},
          {"a loop of no turn", 1 + 4 + 1},
          {"memory.fill of 4096 bytes", 1 + 5 + 4096},
      };
      std::size_t more = 0;
      for (const auto& [name, gas] : byTheEnginesTable)
      {
         INFO(name);
         const auto c = std::find_if(counts.Begin(), counts.End(),
                                     [&](const Json& c) { return text(c["name"]) == name; });
         REQUIRE(c != counts.End());
         const auto wasm     = bytes(text((*c)["module"]));
         const auto argument = static_cast<std::uint32_t>(number((*c)["argument"]));
         CHECK(used(index, wasm, argument) == gas);
         CHECK(used(runtime, wasm, argument) == number((*c)["gas"]));
         CHECK(number((*c)["gas"]) >= gas);
         if (number((*c)["gas"]) > gas)
            ++more;
      }
      // (by a claim's table each counts more, but the first: a function
      // that begins to run and a constant are 1 and 1 by both)
      CHECK(more == byTheEnginesTable.size() - 1);
   }

   // WHERE THE ENGINE STOPS IS NOT WHERE THE GAS RUNS OUT, AND A LIMIT IS
   // HELD EXACTLY ALL THE SAME. The engine looks at what is left where a
   // function begins, at the head of each turn of a loop and after a bulk
   // operator, and stops a call that has used as much as it was given or
   // more. So a call given a little less than it uses may still end, with
   // nothing left. A limit R is exact when the call is given R + 1 and
   // counted over where it fails or ends with nothing left: that is so
   // exactly when it uses more than R.
   SECTION("a limit is exact when the call is given one more")
   {
      for (const auto& c : limit.GetArray())
      {
         const auto name = text(c["name"]);
         INFO(name);
         const auto wasm     = bytes(text(c["module"]));
         const auto argument = static_cast<std::uint32_t>(number(c["argument"]));
         const auto uses     = number(c["gas"]);
         CHECK(used(runtime, wasm, argument) == uses);
         const auto module = compile(runtime, wasm);
         // What the file says of each amount: whether the call ends, and
         // with how much left
         std::map<std::uint64_t, Ran> said;
         REQUIRE(c["given"].IsArray());
         for (const auto& entry : c["given"].GetArray())
         {
            const auto given = number(entry["gas"]);
            INFO("given " << given);
            REQUIRE(entry["ends"].IsBool());
            const bool ends = entry["ends"].GetBool();
            const auto ran  = run(runtime, module, argument, given);
            CHECK(ran.ended == ends);
            if (ends)
               CHECK(ran.left == number(entry["left"]));
            said[given] = ran;
         }
         // Given one more than the limit, over is: failed, or nothing
         // left. For every limit the file has the amount for.
         std::size_t limitsHeld = 0;
         for (const auto& [given, ran] : said)
         {
            if (given == 0)
               continue;
            const auto limitOf = given - 1;
            INFO("a limit of " << limitOf);
            const bool over = !ran.ended || ran.left == 0;
            CHECK(over == (uses > limitOf));
            ++limitsHeld;
         }
         // (limits on both sides of what the call uses)
         CHECK(limitsHeld >= 11);
         CHECK(said.contains(uses));
         // (the amount that decides: one more than the call uses, which
         // is the limit of exactly what it uses)
         CHECK(said.contains(uses + 1));
         CHECK(said.contains(uses + 2));
      }
   }

   // CODE THAT NEVER ENDS STOPS WHEN ITS GAS IS USED, WHEREVER IT LOOPS: in
   // the function its start section names, in its export `start`, in the
   // call
   SECTION("code that never ends stops when its gas is used")
   {
      for (const auto& c : noEnd.GetArray())
      {
         INFO(text(c["name"]));
         const auto module = compile(runtime, bytes(text(c["module"])));
         REQUIRE(c["given"].IsArray());
         CHECK(c["given"].Size() == 4);
         for (const auto& given : c["given"].GetArray())
         {
            INFO("given " << number(given));
            CHECK(run(runtime, module, 0, number(given)) == Ran{false, 0});
         }
      }
   }
}

TEST_CASE("The key of kept code holds the table of costs", "[claim-gas]")
{
   using psibase::Checksum256;
   using psibase::VMOptions;
   const Checksum256  hash      = psibase::sha256("code", 4);
   const VMOptions    vmOptions = {};
   const std::uint8_t vmVersion = 0;
   const auto plainOptions = serviceEngineOptions(wt::float_profile::strict, false, false, false);
   const auto indexOptions = serviceEngineOptions(wt::float_profile::strict, false, false, true);
   const auto claimOptions = claimEngineOptions(wt::float_profile::strict, false, false);
   const auto table        = claimEngine().operator_costs();
   REQUIRE(table.has_value());

   auto bytesOf = [](const Checksum256& digest)
   {
      std::array<std::uint8_t, 32> key;
      std::copy(digest.begin(), digest.end(), key.begin());
      return key;
   };
   // What the key of a module was before there was a table
   auto fields = [&](const wt::engine_options& options)
   {
      return std::tuple{std::string("psibase-wasmtime-artifact-v5"),
                        hash,
                        vmOptions,
                        vmVersion,
                        options.features,
                        std::uint32_t(options.fp),
                        options.backtrace_details,
                        options.debug_info,
                        std::string(wt::build_identity())};
   };

   // The key of every other module is the bytes it was: the formula as
   // it stood before there was a table, written out here again (no bytes
   // of a key can be recorded: the engine's build is in it), in every
   // setting
   const auto plain = artifactKeyOf(hash, vmOptions, vmVersion, plainOptions, nullptr);
   const auto index = artifactKeyOf(hash, vmOptions, vmVersion, indexOptions, nullptr);
   everySetting(
       [&](wt::float_profile profile, bool debug, bool pooled)
       {
          const auto plainOf = serviceEngineOptions(profile, debug, pooled, false);
          const auto indexOf = serviceEngineOptions(profile, debug, pooled, true);
          CHECK(artifactKeyOf(hash, vmOptions, vmVersion, plainOf, nullptr) ==
                bytesOf(psibase::sha256(fields(plainOf))));
          CHECK(artifactKeyOf(hash, vmOptions, vmVersion, indexOf, nullptr) ==
                bytesOf(psibase::sha256(
                    std::tuple_cat(fields(indexOf), std::tuple{std::string("fuel")}))));
       });
   // A claim's is neither
   const auto claims = artifactKeyOf(hash, vmOptions, vmVersion, claimOptions, &*table);
   CHECK(claims != plain);
   CHECK(claims != index);

   // And it is another under any other table: an operator's cost, a cost
   // by size, a name, the order, which of the two lists an entry is in
   std::set<std::array<std::uint8_t, 32>> keys{plain, index, claims};
   std::set<Checksum256>                  digests{costTableDigest(*table)};
   auto                                   another = [&](const char* what, auto&& change)
   {
      INFO(what);
      auto other = *table;
      change(other);
      REQUIRE(other != *table);
      CHECK(keys.insert(artifactKeyOf(hash, vmOptions, vmVersion, claimOptions, &other)).second);
      CHECK(digests.insert(costTableDigest(other)).second);
   };
   another("an operator's cost", [](wt::operator_cost_table& t) { ++t.operators[0].cost; });
   another("the last operator's cost",
           [](wt::operator_cost_table& t) { ++t.operators.back().cost; });
   another("a cost by size", [](wt::operator_cost_table& t) { ++t.by_size[0].cost; });
   another("the last cost by size", [](wt::operator_cost_table& t) { ++t.by_size.back().cost; });
   another("a name", [](wt::operator_cost_table& t) { t.operators[0].name += "x"; });
   another("the order",
           [](wt::operator_cost_table& t)
           {
              // (two operators of unlike cost: the table is another)
              const auto if_ = std::ranges::find(t.operators, "If", &wt::operator_cost::name);
              REQUIRE(if_ != t.operators.end());
              REQUIRE(if_ != t.operators.begin());
              std::swap(*if_, *(if_ - 1));
           });
   another("an operator less", [](wt::operator_cost_table& t) { t.operators.pop_back(); });
   another("the list an entry is in",
           [](wt::operator_cost_table& t)
           {
              t.by_size.insert(t.by_size.begin(), t.operators.back());
              t.operators.pop_back();
           });
   another("no cost by size", [](wt::operator_cost_table& t) { t.by_size.clear(); });

   // A table is in the key where the engine was given one, and there alone
   CHECK_THROWS_AS(artifactKeyOf(hash, vmOptions, vmVersion, claimOptions, nullptr),
                   std::logic_error);
   CHECK_THROWS_AS(artifactKeyOf(hash, vmOptions, vmVersion, plainOptions, &*table),
                   std::logic_error);
   CHECK_THROWS_AS(artifactKeyOf(hash, vmOptions, vmVersion, indexOptions, &*table),
                   std::logic_error);
}

TEST_CASE("Code that counts a claim's gas is kept apart from all other code", "[claim-gas]")
{
   using psibase::WasmCache;
   psibase::ExecutionContext::registerHostFunctions();
   TempDirectory artifacts;
   std::filesystem::permissions(artifacts.path, std::filesystem::perms::owner_all);
   auto stored = [&]
   {
      return std::distance(std::filesystem::recursive_directory_iterator(artifacts.path),
                           std::filesystem::recursive_directory_iterator());
   };
   const auto store = std::make_shared<psibase::NativeAotCache>(artifacts.path);
   // A service, as a node holds one
   const auto                  wasm = psizam::read_wasm(PSIBASE_PSIZAM_DEBUG_SERVICE_WASM);
   const std::span<const char> code{reinterpret_cast<const char*>(wasm.data()), wasm.size()};
   const auto                  hash = psibase::sha256(code.data(), code.size());
   const psibase::VMOptions    options{};
   auto                        compiles = [&](WasmCache& cache)
   {
      cache.compileAhead(hash, code, options, 0);
      cache.finishCompiles();
      REQUIRE(cache.contains(hash, options, 0));
      return cache.stats();
   };

   WasmCache plain{4, store};
   CHECK(!plain.isMetered());
   CHECK(!plain.isForClaims());
   {
      const auto stats = compiles(plain);
      CHECK(stats.compiled == 1);
      CHECK(stats.loaded == 0);
   }
   const auto one = stored();
   REQUIRE(one > 0);

   auto index = WasmCache::metered(4, store);
   CHECK(index.isMetered());
   CHECK(!index.isForClaims());
   {
      const auto stats = compiles(index);
      CHECK(stats.compiled == 1);
      CHECK(stats.loaded == 0);
   }
   CHECK(stored() == 2 * one);

   // The same code, the same limits, the same store: a cache for claims
   // compiles its own and keeps it beside the other two
   auto claims = WasmCache::forClaims(4, store);
   CHECK(claims.isForClaims());
   CHECK(!claims.isMetered());
   {
      const auto stats = compiles(claims);
      CHECK(stats.compiled == 1);
      CHECK(stats.loaded == 0);
   }
   CHECK(stored() == 3 * one);

   // THE NODE'S OWN ENGINES OF A CLAIM'S RUN, which that cache compiled
   // on, and not engines this file makes: what the cache kept is under
   // the key of the recorded table, whole, and under no key of a table
   // with one cost of it another. (The key holds a digest of the table
   // those engines say they count by.)
   {
      const auto                    file = fileOf(PSIBASE_CLAIM_GAS_COST_VECTORS);
      const wt::operator_cost_table recorded{listed(file, "operators"), listed(file, "bySize")};
      const auto                    keyUnder = [&](const wt::operator_cost_table& table)
      {
         return artifactKeyOf(
             hash, options, 0,
             claimEngineOptions(wt::float_profile::strict, psibase::vm::serviceDebugging(), false),
             &table);
      };
      CHECK(store->load(keyUnder(recorded)).has_value());
      auto other = recorded;
      ++other.operators.back().cost;
      CHECK(!store->load(keyUnder(other)).has_value());
      other = recorded;
      ++other.by_size.back().cost;
      CHECK(!store->load(keyUnder(other)).has_value());
   }

   // And each kind gets its own back: nothing is compiled again, and
   // nothing more is kept
   {
      auto       again = WasmCache::forClaims(4, store);
      const auto stats = compiles(again);
      CHECK(stats.compiled == 0);
      CHECK(stats.loaded == 1);
   }
   {
      auto       again = WasmCache::metered(4, store);
      const auto stats = compiles(again);
      CHECK(stats.compiled == 0);
      CHECK(stats.loaded == 1);
   }
   {
      WasmCache  again{4, store};
      const auto stats = compiles(again);
      CHECK(stats.compiled == 0);
      CHECK(stats.loaded == 1);
   }
   CHECK(stored() == 3 * one);
}
