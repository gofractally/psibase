// THE COUNT OF A CLAIM'S RUN (doc/consensus/claims-build.md, 4.1 and 4.4),
// by the node's own functions: what a run of verify code named by its hash
// uses of the gas it was given, on the engines that count a claim's gas.
//
// 1. Everything the code itself runs is counted, from its first operator:
//    the function its start section names, its export `start`, `called`.
//    The gas is given after the instance is made and before anything of
//    the module runs, so code that never ends stops when the gas is used,
//    wherever it loops.
// 2. What a code the run calls runs is the same run's: the gas goes with
//    the call and comes back with what is left.
// 3. An instance of these engines has no gas until it is given some: a
//    run through the node's own cache for claims that states no amount
//    ends at once, in the module's start function too.
// 4. The run pays for its calls to the node: 500 a call but an abort,
//    before the call is looked at; 1 a byte the node copies out of or into
//    the caller's memory and 20 a byte `sha256` hashes, once the bytes
//    are found inside the memory and before they are copied or hashed.
// 5. A code the run calls draws the chain's `setup` the first time the
//    check enters it, after the code is found and before it is loaded.
// 6. Memory is paid by the page: the pages an instance is made with
//    where its context is made, before the instance is; the pages it
//    grows by at its next call to the node and when the entry that grew
//    it ends. The number of the first is the engine library's, read from
//    the module the node's own cache of those engines compiled, and it is
//    what the instance then has.
// 7. What the node takes for its calls is what the recorded file says
//    (the member `node` of doc/consensus/vectors/claim-gas-costs.json).
// 8. What a check by the stored P-384 checker counts is, to the unit,
//    what the Rust node program pinned for the same module and the same
//    signature.
//
// NOT HERE: the gate at a grow, by which the Rust node ends a run at a
// grow it cannot cover before anything is mapped
// (doc/consensus/cpp-follows.md, "The gate of grows"). Every grow of
// these rows is one the run can cover where it is made, but those of the
// rows of a price no run can hold, which say so.
//
// Every run here is made by the test's own hand, as the Rust tests of the
// same names make theirs. The doors that count a claim's run, and the
// budget they hold it to, are ClaimBudgetTests'.
// The modules are assembled by hand, operator for operator the modules
// the Rust tests write as text, and the counts are the same numbers.
//
// The Rust node's rows (rust/node/psinode-native/tests/native_functions.rs):
// what_a_claims_code_runs_while_it_starts_is_counted,
// what_a_callee_runs_is_counted_in_the_callers_run,
// a_run_on_the_claim_engines_that_is_given_no_gas_has_none,
// a_claims_code_pays_for_its_calls_to_the_node (but its last row, the
// bytes of `writeConsole` on a chain for debugging; and with rows more,
// of handles that are no list, of bytes delivered into room the caller's
// `psibase_alloc` makes, and of bytes outside the caller's memory),
// a_code_a_claims_code_calls_draws_its_setup_once and
// the_memory_of_a_claims_code_is_paid_by_the_page (with rows more, of
// where the pages an instance grew by are drawn; and with a case more,
// of the pages the node draws by at making held to those the instance
// then has); and of the engine (rust/node/psizam/tests/engine.rs)
// an_instance_of_a_claim_engine_has_no_gas_until_it_is_given_some; and of
// the stored checkers
// (rust/node/psinode-native/tests/claim_gas_checkers.rs) the line of the
// P-384 checker of what_the_stored_checkers_use.
#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/Failure.hpp>
#include <psibase/NativeFunctions.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/claimDraws.hpp>
#include <psibase/claims.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>

#include <rapidjson/document.h>
#include <catch2/catch_test_macros.hpp>

#include <charconv>
#include <cstdint>
#include <cstring>
#include <fstream>
#include <initializer_list>
#include <iterator>
#include <map>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

using namespace psibase;

namespace
{
   // The node's refusal of a run that used more than it was given
   const std::string over = "a run is over the budget";
   // (3.2, V3 of a code the run calls)
   const std::string callsNotHeld = "verify code calls code this chain does not hold";
   const std::string noDatabase   = "service may not open databases";
   const std::string noList       = "Expected list of handles";

   // What a run is given where the test wants to know what it uses
   constexpr std::uint64_t ample = std::uint64_t{1} << 40;

   // THE COUNTS, BY HAND (4.1): one for each operator but those that weigh
   // more, one for each function of the module that begins to run; and
   // what the node takes.
   constexpr std::uint64_t nodeCall = 500;
   constexpr std::uint64_t callOp   = 64;
   constexpr std::uint64_t ifOp     = 8;
   // By which a code of these tests accepts: two constants, the `call` of
   // `setRetval`, what a call to the node costs and the one byte 01
   constexpr std::uint64_t accepts = 2 + callOp + nodeCall + 1;
   // The operators of a `call` by hash whose answer is dropped: eight
   // arguments, the `call`, the `drop`
   constexpr std::uint64_t calls = 8 + callOp + 1;
   // The 32 bytes of a hash that a `call` by hash hands the node
   constexpr std::uint64_t hashBytes = 32;
   // What a code of these tests counts where it is handed arguments: its
   // `psibase_alloc` runs, the function and its one operator
   constexpr std::uint64_t handed = 2;
   // What the node takes for a `call` by hash with no arguments that is
   // answered one byte (the callee's 01)
   constexpr std::uint64_t answered = nodeCall + hashBytes + 1;

   static_assert(nodeCall == claim_draws::call);
   static_assert(claim_draws::byteCopied == 1 && claim_draws::byteHashed == 20);

   SharedDatabase temporaryDatabase()
   {
      return SharedDatabase{
          {}, {1 << 26, 1 << 26, 1 << 26, 1 << 26}, psibase::storage::open_mode::temporary};
   }

   // MODULES, ASSEMBLED BY HAND
   using Module = std::vector<unsigned char>;
   // The operators of a function, without its locals and its `end`
   using Code = std::vector<unsigned char>;

   void uleb(Module& out, std::uint32_t value)
   {
      do
      {
         unsigned char byte = value & 0x7f;
         value >>= 7;
         out.push_back(value ? byte | 0x80 : byte);
      } while (value);
   }
   // (a constant that is not negative)
   void constant(Module& out, unsigned char op, std::uint32_t value)
   {
      out.push_back(op);
      while (value >= 0x40)
      {
         out.push_back((value & 0x7f) | 0x80);
         value >>= 7;
      }
      out.push_back(value);
   }
   void named(Module& out, std::string_view name)
   {
      uleb(out, name.size());
      out.insert(out.end(), name.begin(), name.end());
   }
   void section(Module& out, unsigned char id, const Module& payload)
   {
      out.push_back(id);
      uleb(out, payload.size());
      out.insert(out.end(), payload.begin(), payload.end());
   }

   Code operator+(Code left, const Code& right)
   {
      left.insert(left.end(), right.begin(), right.end());
      return left;
   }
   Code i32c(std::uint32_t value)
   {
      Code code;
      constant(code, 0x41, value);
      return code;
   }
   Code i64c(std::uint32_t value)
   {
      Code code;
      constant(code, 0x42, value);
      return code;
   }
   // The functions a checker imports, by their indexes
   enum class Import : unsigned char
   {
      setRetval     = 0,
      abortMessage  = 1,
      callCode      = 2,
      kvOpen        = 3,
      getResult     = 4,
      sha256Of      = 5,
      importHandles = 6,
      exportHandles = 7,
   };
   Code callOf(Import import)
   {
      return {0x10, static_cast<unsigned char>(import)};
   }
   const Code dropped{0x1a};
   // A function body of `n` operators and nothing else
   Code nops(std::size_t n)
   {
      return Code(n, 0x01);
   }
   // (loop $again (br $again))
   const Code forEver{0x03, 0x40, 0x0c, 0x00, 0x0b};
   // The three operators by which a code accepts: the byte 01 its memory
   // holds at 0 is what it returns
   const Code accepting = i32c(0) + i32c(1) + callOf(Import::setRetval);
   // (local.get $method), the third of the five words `called` is
   // entered with; and the fourth, where a checker finds what it was
   // handed
   const Code itsMethod{0x20, 2};
   const Code atArguments{0x20, 3};
   // Where a module holds the hash `Items::holds` gave it
   const Code at2048 = i32c(2048);
   // `call` of the code whose hash the caller's memory holds at `hashAt`,
   // with this method and no arguments, the answer dropped: ten operators
   Code callAndDrop(const Code& hashAt, const Code& method)
   {
      return i64c(0) + i64c(0) + method + hashAt + i32c(32) + i64c(0) + i32c(512) + i32c(16) +
             callOf(Import::callCode) + dropped;
   }
   // (if (i64.eq (local.get $method) (i64.const 1)) (then nop nop (return)))
   // and then the call of the code its arguments name, with the method 1:
   // a code that calls itself, by the hash it is handed
   const Code callsItself = itsMethod + i64c(1) + Code{0x51, 0x04, 0x40, 0x01, 0x01, 0x0f, 0x0b} +
                            callAndDrop(atArguments, i64c(1));

   // More of a module before its `called`
   struct Items
   {
      // (func $begin BODY) (start $begin)
      std::optional<Code> begin;
      // (func (export "start") (param i64) BODY)
      std::optional<Code> start;
      // (data (i32.const 2048) HASH)
      std::optional<Checksum256> holds;
      // (memory (export "memory") PAGES [MOST])
      std::uint32_t                pages = 1;
      std::optional<std::uint32_t> most;
      // (data (i32.const AT) "\01")
      std::optional<std::uint32_t> byteAt;
   };

   // A CHECKER, operator for operator the module the Rust tests write
   // (`checker_with`):
   //
   //   (module
   //     (import "env" "setRetval" (func (param i32 i32)))
   //     (import "env" "abortMessage" (func (param i32 i32)))
   //     (import "env" "call"
   //       (func (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
   //     (import "env" "kvOpen" (func (param i32 i32 i32 i32) (result i32)))
   //     (import "env" "getResult" (func (param i32 i32 i32) (result i64)))
   //     (import "env" "sha256" (func (param i32 i32 i32)))
   //     (import "env" "importHandles" (func (param i32 i32) (result i64)))
   //     (import "env" "exportHandles" (func (param i32 i32)))
   //     (memory (export "memory") 1)        (or as ITEMS say)
   //     (data (i32.const 0) "\01\00no")
   //     (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
   //     ITEMS
   //     (func (export "called") (param i64 i64 i64 i32 i32) BODY))
   Module checkerWith(const Items& items, const Code& body)
   {
      constexpr unsigned char i32 = 0x7f, i64 = 0x7e;
      Module                  module{0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00};
      Module                  types{10};
      auto                    type = [&](std::initializer_list<unsigned char> parameters,
                                         std::initializer_list<unsigned char> results)
      {
         types.push_back(0x60);
         types.push_back(parameters.size());
         types.insert(types.end(), parameters);
         types.push_back(results.size());
         types.insert(types.end(), results);
      };
      // 0: setRetval's, abortMessage's and exportHandles'
      type({i32, i32}, {});
      // 1: call's
      type({i64, i64, i64, i32, i32, i64, i32, i32}, {i64});
      // 2: kvOpen's
      type({i32, i32, i32, i32}, {i32});
      // 3: getResult's
      type({i32, i32, i32}, {i64});
      // 4: sha256's
      type({i32, i32, i32}, {});
      // 5: importHandles'
      type({i32, i32}, {i64});
      // 6: psibase_alloc's
      type({i32}, {i32});
      // 7: $begin's
      type({}, {});
      // 8: the export start's
      type({i64}, {});
      // 9: called's
      type({i64, i64, i64, i32, i32}, {});
      section(module, 1, types);
      Module imports{8};
      auto   import = [&](std::string_view name, unsigned char type)
      {
         named(imports, "env");
         named(imports, name);
         imports.insert(imports.end(), {0, type});
      };
      import("setRetval", 0);
      import("abortMessage", 0);
      import("call", 1);
      import("kvOpen", 2);
      import("getResult", 3);
      import("sha256", 4);
      import("importHandles", 5);
      import("exportHandles", 0);
      section(module, 2, imports);

      // The functions after the eight imports, in the order of the text:
      // psibase_alloc (8), $begin, the export start, called
      std::vector<std::pair<unsigned char, Code>> functions;
      functions.emplace_back(6, i32c(1024));
      std::optional<unsigned char> begin, start;
      if (items.begin)
      {
         begin = static_cast<unsigned char>(8 + functions.size());
         functions.emplace_back(7, *items.begin);
      }
      if (items.start)
      {
         start = static_cast<unsigned char>(8 + functions.size());
         functions.emplace_back(8, *items.start);
      }
      const auto called = static_cast<unsigned char>(8 + functions.size());
      functions.emplace_back(9, body);

      Module declared{static_cast<unsigned char>(functions.size())};
      for (const auto& function : functions)
         declared.push_back(function.first);
      section(module, 3, declared);
      // one memory: of one page, or as the items say
      Module memory{1, static_cast<unsigned char>(items.most ? 1 : 0)};
      uleb(memory, items.pages);
      if (items.most)
         uleb(memory, *items.most);
      section(module, 5, memory);
      Module exports{static_cast<unsigned char>(start ? 4 : 3)};
      named(exports, "memory");
      exports.insert(exports.end(), {2, 0});
      named(exports, "psibase_alloc");
      exports.insert(exports.end(), {0, 8});
      if (start)
      {
         named(exports, "start");
         exports.insert(exports.end(), {0, *start});
      }
      named(exports, "called");
      exports.insert(exports.end(), {0, called});
      section(module, 7, exports);
      if (begin)
         section(module, 8, {*begin});
      Module code{static_cast<unsigned char>(functions.size())};
      for (const auto& function : functions)
      {
         // (no locals, the operators, `end`)
         uleb(code, function.second.size() + 2);
         code.push_back(0);
         code.insert(code.end(), function.second.begin(), function.second.end());
         code.push_back(0x0b);
      }
      section(module, 10, code);
      Module data{static_cast<unsigned char>(1 + (items.holds ? 1 : 0) + (items.byteAt ? 1 : 0)),
                  0};
      constant(data, 0x41, 0);
      data.insert(data.end(), {0x0b, 4, 1, 0, 'n', 'o'});
      if (items.holds)
      {
         data.push_back(0);
         constant(data, 0x41, 2048);
         data.push_back(0x0b);
         uleb(data, items.holds->size());
         data.insert(data.end(), items.holds->begin(), items.holds->end());
      }
      if (items.byteAt)
      {
         data.push_back(0);
         constant(data, 0x41, *items.byteAt);
         data.insert(data.end(), {0x0b, 1, 1});
      }
      section(module, 11, data);
      return module;
   }
   Module checker(const Code& body)
   {
      return checkerWith({}, body);
   }

   // A CHAIN, AND A RUN ON IT

   // A state that holds code a run can name, and a block on it. `cache`
   // is the cache of every thread of the node.
   struct AChain
   {
      SharedDatabase                 database = temporaryDatabase();
      SharedState                    shared;
      std::unique_ptr<SystemContext> system;
      std::optional<BlockContext>    block;

      explicit AChain(WasmCache cache = WasmCache{16})
          : shared{database, std::move(cache)}, system{shared.getSystemContext()}
      {
         ExecutionContext::registerHostFunctions();
         block.emplace(*system, database.getHead(), database.createWriter(), true);
         block->active = true;
      }
      ~AChain()
      {
         block.reset();
         shared.addSystemContext(std::move(system));
      }

      // Stores a module as code the chain runs: its hash
      Checksum256 stored(const Module& module)
      {
         const auto row = codeRowOfModule(module, 0, 0);
         block->db.kvPut(row.db, row.key(), row);
         return row.codeHash;
      }
      // Stores a checker whose `called` is `body` and then the three
      // operators by which it accepts: its hash
      Checksum256 storedChecker(const Items& items, const Code& body)
      {
         return stored(checkerWith(items, body + accepting));
      }
      // Stores a checker that calls the code of this hash `times` times,
      // with its own method and no arguments, and then accepts: its hash
      Checksum256 storedCaller(const Checksum256& callee, std::size_t times)
      {
         Code body;
         for (std::size_t i = 0; i < times; ++i)
            body = body + callAndDrop(at2048, itsMethod);
         return storedChecker({.holds = callee}, body);
      }
   };

   Action verifyBy(const Checksum256& code, std::span<const char> arguments = {})
   {
      return actionByHash(code, MethodNumber{"verifySys"}, arguments);
   }
   std::span<const char> bytesOf(const Checksum256& hash)
   {
      return {reinterpret_cast<const char*>(hash.data()), hash.size()};
   }

   // What something a context was asked ended with: the words of its
   // failure, or these
   const std::string itEnded = "(it ended)";
   template <typename F>
   std::string saidBy(F&& asked)
   {
      try
      {
         asked();
         return itEnded;
      }
      catch (const std::exception& e)
      {
         return e.what();
      }
   }

   // A COUNTED RUN OF THE CODE OF A HASH, as a claim's code is run: in the
   // mode `verify`, by the action that names the code. What it failed
   // with, what is kept of the run (nothing: it is over what it was
   // given), the gas left, the codes it called, and how many pages of
   // memory the instances of the run held when it ended, whether or not
   // it was over.
   struct Ran
   {
      std::string                   said;
      std::optional<claim_gas::Run> run;
      std::uint64_t                 left = 0;
      std::vector<Checksum256>      calledCodes;
      std::uint64_t                 held = 0;
      bool                          ended() const { return said == itEnded; }
   };
   Ran claimRunOf(AChain&               chain,
                  const Checksum256&    code,
                  std::span<const char> arguments,
                  std::uint64_t         gas,
                  ClaimDraws            draws)
   {
      SignedTransaction  none;
      TransactionTrace   trace;
      TransactionContext context{*chain.block, none, trace, DbMode::verify()};
      context.countClaim(gas, draws);
      Ran ran;
      ran.said = saidBy(
          [&]
          {
             context.execNonTrxAction(0, verifyBy(code, arguments),
                                      trace.actionTraces.emplace_back());
          });
      REQUIRE(context.fuel);
      ran.run         = context.claimRun();
      ran.left        = *context.fuel;
      ran.calledCodes = context.claimCalledCodes;
      ran.held        = context.claimPages;
      return ran;
   }
   // The same with no arguments and nothing drawn for a code or a page
   Ran countedRun(AChain& chain, const Checksum256& code, std::uint64_t gas)
   {
      return claimRunOf(chain, code, {}, gas, ClaimDraws::nothing());
   }
   // What a run uses, given far more than it needs: the engine's count
   // and what the node takes for its calls
   std::uint64_t counted(AChain&               chain,
                         const Checksum256&    code,
                         std::span<const char> arguments = {})
   {
      const auto ran = claimRunOf(chain, code, arguments, ample, ClaimDraws::nothing());
      INFO("the run said: " << ran.said);
      REQUIRE(ran.ended());
      return ample - ran.left;
   }
   // What is kept of a run that ended and is not over
   claim_gas::Run kept(AChain& chain, const Checksum256& code, ClaimDraws draws)
   {
      const auto ran = claimRunOf(chain, code, {}, ample, draws);
      INFO("the run said: " << ran.said);
      REQUIRE(ran.ended());
      REQUIRE(ran.run);
      return *ran.run;
   }
}  // namespace

// EVERYTHING A CLAIM'S CODE ITSELF RUNS IS COUNTED, FROM ITS FIRST OPERATOR
// (4.4, "The order of calls"). Every `called` here is 3 with two `nop`,
// the function and the two, and then it accepts.
TEST_CASE("What a claim's code runs while it starts is counted")
{
   AChain     chain;
   const Code begins         = nops(4);
   const Code exported       = nops(3);
   const auto plain          = chain.storedChecker({}, nops(2));
   const auto withExport     = chain.storedChecker({.start = exported}, nops(2));
   const auto withSection    = chain.storedChecker({.begin = begins}, nops(2));
   const auto withBoth       = chain.storedChecker({.begin = begins, .start = exported}, nops(2));
   const auto exportForEver  = chain.storedChecker({.start = forEver}, nops(2));
   const auto sectionForEver = chain.storedChecker({.begin = forEver}, nops(2));
   const auto calledForEver  = chain.storedChecker({}, forEver);

   // `called` alone
   CHECK(counted(chain, plain) == 3 + accepts);
   // The export `start` before it: the function, and its three
   CHECK(counted(chain, withExport) == 4 + 3 + accepts);
   // The function of the start section before it: the function, its four
   CHECK(counted(chain, withSection) == 5 + 3 + accepts);
   // Both, the start section's first
   CHECK(counted(chain, withBoth) == 5 + 4 + 3 + accepts);

   // A limit is held as for any run (4.4): given one more than the limit,
   // over is nothing left. What `withBoth` uses, 12 and its accept, to
   // the unit. (Given exactly that, it ends, with nothing left: over.)
   const std::uint64_t uses = 12 + accepts;
   {
      const auto ran = countedRun(chain, withBoth, uses + 1);
      CHECK(ran.ended());
      CHECK(ran.left == 1);
      CHECK(ran.run);
   }
   {
      const auto ran = countedRun(chain, withBoth, uses);
      CHECK(ran.ended());
      CHECK(ran.left == 0);
      CHECK(!ran.run);
   }
   // (the last four: the gas ends in the `call` of the accept, the 12 and
   // the two constants before it; and in the call to the node, at its 500
   // and at its byte)
   const std::uint64_t operators = 12 + 2 + callOp;
   for (const std::uint64_t limit :
        {std::uint64_t{0}, std::uint64_t{4}, std::uint64_t{5}, std::uint64_t{8}, std::uint64_t{9},
         std::uint64_t{10}, std::uint64_t{13}, std::uint64_t{14}, std::uint64_t{15}, operators - 1,
         operators, operators + nodeCall - 1})
   {
      INFO("a limit of " << limit);
      const auto ran = countedRun(chain, withBoth, limit + 1);
      CHECK(!ran.ended());
      CHECK(ran.left == 0);
      CHECK(!ran.run);
   }

   // CODE THAT NEVER ENDS: it stops with nothing left, whatever it is
   // given and wherever it loops
   const std::pair<const char*, Checksum256> endless[] = {
       {"the export start", exportForEver},
       {"the start section's function", sectionForEver},
       {"called", calledForEver},
   };
   for (const auto& [name, code] : endless)
      for (const std::uint64_t gas : {1, 2, 1000, 1'000'000})
      {
         INFO(name << ", given " << gas);
         const auto ran = countedRun(chain, code, gas);
         CHECK(!ran.ended());
         CHECK(ran.left == 0);
      }
}

// WHAT THE CODE A CLAIM'S CODE CALLS RUNS IS THE SAME RUN'S: the gas goes
// with the call and comes back with what is left (4.4, "The order of
// calls"). One count for the whole check, across every code it enters.
TEST_CASE("What a callee runs is counted in the caller's run")
{
   AChain     chain;
   const Code exported = nops(3);
   const Code begins   = nops(4);

   // A callee by itself: its export `start` (4), `called` (3), its accept
   const auto callee = chain.storedChecker({.start = exported}, nops(2));
   CHECK(counted(chain, callee) == 4 + 3 + accepts);
   // Called once: the caller's function, the operators of the call, what
   // the node takes for it, and its accept; and the callee's seven and
   // its accept
   const auto          once     = chain.storedCaller(callee, 1);
   const std::uint64_t onceUses = 1 + calls + answered + accepts + 7 + accepts;
   CHECK(counted(chain, once) == onceUses);
   // Called twice: the callee has one instance for the whole check, so
   // its `start` runs once
   const auto twice = chain.storedCaller(callee, 2);
   CHECK(counted(chain, twice) == 1 + 2 * (calls + answered) + accepts + 4 + 2 * (3 + accepts));
   // A callee with a start section (5), then `called` (3) and its accept
   const auto withSection  = chain.storedChecker({.begin = begins}, nops(2));
   const auto callsSection = chain.storedCaller(withSection, 1);
   CHECK(counted(chain, callsSection) == 1 + calls + answered + accepts + 8 + accepts);
   // Through two codes: each caller's function, call and accept, and the
   // last callee's seven and its accept
   const auto through = chain.storedCaller(once, 1);
   CHECK(counted(chain, through) == 2 * (1 + calls + answered + accepts) + 7 + accepts);
   // A code that calls itself, by the hash it is handed as its arguments
   // (code cannot know its own hash: H.5): the same instance is entered
   // again. The first entry: the function, four operators that look at
   // the method (three and the `if`), those of the call, its accept. The
   // second: the function, the four, and `nop nop return`: it returns
   // nothing, so its caller's `call` is answered no byte.
   const auto own = chain.storedChecker({}, callsItself);
   CHECK(counted(chain, own, bytesOf(own)) ==
         handed + 2 * (1 + 3 + ifOp) + calls + nodeCall + hashBytes + accepts + 3);

   // THE LIMIT IS OF THE WHOLE RUN: of what `once` uses the callee uses
   // its seven and its accept, in the middle. Given one more than a limit
   // under the whole it is over (nothing left), wherever the gas ran out:
   // in the caller, in the call to the node, in the callee, in the
   // callee's call, and after it in the caller again; given one more
   // than the whole it is not. (`entered`: what the run has used where
   // the callee begins, the caller's function, its eight arguments, the
   // `call`, the node's 500 and the 32 bytes of the hash.)
   {
      const auto ran = countedRun(chain, once, onceUses + 1);
      CHECK(ran.ended());
      CHECK(ran.left == 1);
   }
   const std::uint64_t entered = 1 + 8 + callOp + nodeCall + hashBytes;
   for (const std::uint64_t limit :
        {std::uint64_t{9}, std::uint64_t{10}, 9 + callOp, entered - 1, entered + 5,
         entered + 7 + 2 + callOp + 7, entered + 7 + accepts + 1, onceUses - accepts, onceUses - 2})
   {
      INFO("a limit of " << limit);
      const auto ran = countedRun(chain, once, limit + 1);
      CHECK(!ran.ended());
      CHECK(ran.left == 0);
   }

   // A CALLEE THAT NEVER ENDS stops the whole run, with nothing left: in
   // its export `start`, in its start section's function, in `called`
   const std::pair<const char*, Checksum256> endless[] = {
       {"the export start", chain.storedChecker({.start = forEver}, nops(2))},
       {"the start section's function", chain.storedChecker({.begin = forEver}, nops(2))},
       {"called", chain.storedChecker({}, forEver)},
   };
   for (const auto& [name, code] : endless)
   {
      const auto callsIt = chain.storedCaller(code, 1);
      for (const std::uint64_t gas : {15, 1000, 1'000'000})
      {
         INFO("a callee that loops in " << name << ", given " << gas);
         const auto ran = countedRun(chain, callsIt, gas);
         CHECK(!ran.ended());
         CHECK(ran.left == 0);
      }
   }
}

// AN INSTANCE OF A CLAIM ENGINE HAS NO GAS UNTIL IT IS GIVEN SOME (4.4,
// "The order of calls"). Nothing but a claim's counted run may use those
// engines; a run on them that states no amount is not run on what the
// engine made the instance with, nor on what an earlier run left in it:
// it ends at once, a new instance and one that ran before alike, and code
// that never ends too, wherever it loops. Through the node's own cache
// for claims, as the cache of the node.
TEST_CASE("A run on the claim engines that is given no gas has none")
{
   AChain     chain{WasmCache::forClaims(16)};
   const auto plain = chain.storedChecker({}, nops(2));

   SignedTransaction none;
   auto runs = [&](TransactionContext& context, TransactionTrace& trace, const Checksum256& code)
   {
      return saidBy(
          [&] { context.execNonTrxAction(0, verifyBy(code), trace.actionTraces.emplace_back()); });
   };
   // No amount stated: the run ends before the code's first operator.
   std::string noGas;
   {
      TransactionTrace   trace;
      TransactionContext context{*chain.block, none, trace, DbMode::verify()};
      REQUIRE(!context.fuel);
      noGas = runs(context, trace, plain);
      // (first, and it stops the case: the codes below would not end on
      // gas that was not given)
      REQUIRE(noGas != itEnded);
      CHECK(!context.fuel);
   }
   // So too code that never ends: in the function its start section
   // names, in its export `start`, in `called`
   const std::pair<const char*, Checksum256> endless[] = {
       {"the start section's function", chain.storedChecker({.begin = forEver}, nops(2))},
       {"the export start", chain.storedChecker({.start = forEver}, nops(2))},
       {"called", chain.storedChecker({}, forEver)},
   };
   for (const auto& [name, code] : endless)
   {
      INFO("code that loops in " << name);
      TransactionTrace   trace;
      TransactionContext context{*chain.block, none, trace, DbMode::verify()};
      CHECK(runs(context, trace, code) == noGas);
   }

   TransactionTrace   trace;
   TransactionContext context{*chain.block, none, trace, DbMode::verify()};
   // Given what it uses and ten more, it runs and leaves the ten...
   context.fuel = 3 + accepts + 10;
   CHECK(runs(context, trace, plain) == itEnded);
   CHECK(context.fuel == std::uint64_t{10});
   // ...and a second run on the instance it made (the same 3 and its
   // accept: this code has no `start`) leaves what it does not use...
   CHECK(saidBy([&] { context.execAgain(3 + accepts + 10, verifyBy(plain)); }) == itEnded);
   CHECK(context.fuel == std::uint64_t{10});
   // ...none of which is there for a run on that instance that states no
   // amount.
   context.fuel.reset();
   CHECK(runs(context, trace, plain) == noGas);

   // (On the engines that count nothing a run that states no amount runs,
   // as it did: there is no gas to give.)
   AChain     uncounted;
   const auto same = uncounted.storedChecker({}, nops(2));
   REQUIRE(same == plain);
   TransactionTrace   other;
   TransactionContext plainly{*uncounted.block, none, other, DbMode::verify()};
   CHECK(runs(plainly, other, same) == itEnded);
   CHECK(!plainly.fuel);
}

// A CLAIM'S CODE PAYS FOR ITS CALLS TO THE NODE (4.1, "The node's
// calls"): 500 for a call, taken before the call is looked at, but not
// for an abort; 1 for each byte the node copies out of or into the
// caller's memory and 20 for each byte `sha256` hashes, taken once the
// bytes are found inside the memory and before they are copied or
// hashed.
TEST_CASE("A claim's code pays for its calls to the node")
{
   AChain chain;
   // A checker that does nothing and accepts: its function and its accept
   constexpr std::uint64_t frame    = 1 + accepts;
   auto                    usesWith = [&](const Items& items, const Code& body)
   { return counted(chain, chain.storedChecker(items, body)); };
   auto uses = [&](const Code& body) { return usesWith({}, body); };
   CHECK(uses({}) == frame);

   // setRetval: the bytes it is handed
   CHECK(uses(i32c(8) + i32c(0) + callOf(Import::setRetval)) == frame + 2 + callOp + nodeCall);
   CHECK(uses(i32c(8) + i32c(300) + callOf(Import::setRetval)) ==
         frame + 2 + callOp + nodeCall + 300);
   // sha256: the bytes it hashes
   CHECK(uses(i32c(0) + i32c(0) + i32c(2000) + callOf(Import::sha256Of)) ==
         frame + 3 + callOp + nodeCall);
   CHECK(uses(i32c(0) + i32c(100) + i32c(2000) + callOf(Import::sha256Of)) ==
         frame + 3 + callOp + nodeCall + 20 * 100);
   // importHandles: the list it is answered (of none), and exportHandles:
   // the list it hands over
   const std::uint64_t noHandles = psio::to_pssz(std::vector<std::uint32_t>{}).size();
   const Code          imports   = i32c(3000) + i32c(64) + callOf(Import::importHandles) + dropped;
   CHECK(uses(imports) == frame + 3 + callOp + nodeCall + noHandles);
   CHECK(uses(imports + i32c(3000) + i32c(noHandles) + callOf(Import::exportHandles)) ==
         frame + (3 + callOp) + (2 + callOp) + 2 * nodeCall + 2 * noHandles);

   // (bytes that are no list of handles are paid as they are handed
   // over, before they are read as a list: three bytes are no list)
   {
      const auto notAList =
          chain.stored(checker(i32c(3000) + i32c(3) + callOf(Import::exportHandles)));
      const auto ran = countedRun(chain, notAList, ample);
      CHECK(ran.said == noList);
      REQUIRE(ran.run);
      CHECK(ran.run->counted == 1 + (2 + callOp) + nodeCall + 3);
   }

   // WHAT LIES OUTSIDE THE CALLER'S MEMORY IS NOT PAID FOR. The call is
   // (the 500); then the node finds the bytes outside the one page and
   // says so, before it takes anything for them: bytes handed over
   // (setRetval, exportHandles, the arguments of `call`), bytes to hash,
   // and the 32 bytes `sha256` writes, which are looked for before a
   // byte is hashed. (The Rust node finds them between the 500 and the
   // function, rust/node/psizam/src/engine/host.rs: READ there, and no
   // row of its tests is the twin of these.)
   {
      const std::string noSpan    = "host span is outside linear memory";
      const std::string noPointer = "host pointer is outside linear memory";
      struct Outside
      {
         const char*   name;
         Code          body;
         std::uint64_t before;
         std::string   said;
      };
      const Outside outside[] = {
          {"setRetval", i32c(65000) + i32c(1000) + callOf(Import::setRetval), 2, noSpan},
          {"exportHandles", i32c(65000) + i32c(1000) + callOf(Import::exportHandles), 2, noSpan},
          {"sha256 of bytes outside",
           i32c(65000) + i32c(1000) + i32c(2000) + callOf(Import::sha256Of), 3, noSpan},
          {"sha256 written outside", i32c(0) + i32c(100) + i32c(65530) + callOf(Import::sha256Of),
           3, noPointer},
          {"call",
           i64c(0) + i64c(0) + itsMethod + i32c(65000) + i32c(1000) + i64c(0) + i32c(512) +
               i32c(16) + callOf(Import::callCode) + dropped,
           8, noSpan},
      };
      for (const auto& [name, body, before, said] : outside)
      {
         INFO(name);
         const auto          code = chain.stored(checker(body));
         const std::uint64_t uses = 1 + before + callOp + nodeCall;
         {
            const auto ran = countedRun(chain, code, ample);
            CHECK(ran.said == said);
            REQUIRE(ran.run);
            CHECK(ran.run->counted == uses);
         }
         // (a run with one more than the call is not over its budget: the
         // bytes it could not pay for are not asked of it)
         {
            const auto ran = countedRun(chain, code, uses + 1);
            CHECK(ran.said == said);
            CHECK(ran.left == 1);
         }
      }
   }

   // `call`: the bytes of the action it hands over (the 32 of the hash
   // and 40 of arguments), and of the answer, those that fit where it
   // asked for them (16 of 300). The callee is handed 40 bytes (its
   // psibase_alloc runs), and returns 300 bytes without accepting.
   const auto longAnswer = chain.stored(checker(i32c(8) + i32c(300) + callOf(Import::setRetval)));
   const std::uint64_t calleeUses = handed + 1 + (2 + callOp) + nodeCall + 300;
   const Items         holdsLong{.holds = longAnswer};
   const Code asks = i64c(0) + i64c(0) + itsMethod + i32c(2048) + i32c(72) + i64c(0) + i32c(512) +
                     i32c(16) + callOf(Import::callCode) + dropped;
   const std::uint64_t callUses = calls + nodeCall + hashBytes + 40 + calleeUses + 16;
   CHECK(usesWith(holdsLong, asks) == frame + callUses);
   // getResult: the bytes it writes (100 of the 300; from 250 on, 50)
   CHECK(usesWith(holdsLong, asks + i32c(3000) + i32c(100) + i32c(0) + callOf(Import::getResult) +
                                 dropped) == frame + callUses + 4 + callOp + nodeCall + 100);
   CHECK(usesWith(holdsLong, asks + i32c(3000) + i32c(400) + i32c(250) + callOf(Import::getResult) +
                                 dropped) == frame + callUses + 4 + callOp + nodeCall + 50);
   // (with no destination the node asks the caller's `psibase_alloc` for
   // room for the whole of it: the 300 bytes, and what the export runs)
   CHECK(usesWith(holdsLong,
                  asks + i32c(0) + i32c(0) + i32c(0) + callOf(Import::getResult) + dropped) ==
         frame + callUses + 4 + callOp + nodeCall + 300 + handed);

   // AN ABORT COSTS NO CALL: a callee that aborts with "no", and its
   // caller, which is told and aborts in turn. The caller's function and
   // call, the node's 500 and 32 bytes, the two bytes of what the callee
   // said, the callee's function, two constants and `call`, and the
   // caller's two constants and `call`.
   const Code aborting = i32c(2) + i32c(2) + callOf(Import::abortMessage);
   const auto aborts   = chain.stored(checker(aborting));
   const auto told =
       chain.stored(checkerWith({.holds = aborts}, callAndDrop(at2048, itsMethod) + aborting));
   {
      const auto ran = countedRun(chain, told, ample);
      CHECK(ran.said == "no");
      REQUIRE(ran.run);
      CHECK(ran.run->counted == 1 + calls + nodeCall + hashBytes + 2 + (3 + callOp) + (2 + callOp));
   }
   {
      const auto ran = countedRun(chain, aborts, ample);
      CHECK(ran.said == "no");
      REQUIRE(ran.run);
      CHECK(ran.run->counted == 3 + callOp);
   }

   // A CALL THE NODE REFUSES IS PAID BEFORE IT IS LOOKED AT: kvOpen,
   // which no verify code may call, whatever it names
   for (const std::uint32_t prefix : {0, 16})
   {
      INFO("a prefix of " << prefix);
      const auto opens = chain.stored(
          checker(i32c(0) + i32c(0) + i32c(prefix) + i32c(1) + callOf(Import::kvOpen) + dropped));
      const auto ran = countedRun(chain, opens, ample);
      CHECK(ran.said == noDatabase);
      REQUIRE(ran.run);
      CHECK(ran.run->counted == 1 + 4 + callOp + nodeCall);
   }

   // A RUN THAT CANNOT PAY FOR A CALL IS OVER ITS BUDGET, in the node's
   // words and with nothing left: at the 500, at a byte, and at what
   // comes after the call. Code that returns 300 bytes and then accepts.
   const auto returns = chain.storedChecker({}, i32c(8) + i32c(300) + callOf(Import::setRetval));
   const std::uint64_t first = 1 + 2 + callOp;
   const std::uint64_t whole = frame + 2 + callOp + nodeCall + 300;
   {
      const auto ran = countedRun(chain, returns, whole + 1);
      CHECK(ran.ended());
      CHECK(ran.left == 1);
   }
   for (const std::uint64_t given : {first, first + nodeCall - 1, first + nodeCall,
                                     first + nodeCall + 299, whole - accepts, whole - 1})
   {
      INFO("given " << given);
      const auto ran = countedRun(chain, returns, given);
      CHECK(ran.said == over);
      CHECK(ran.left == 0);
      CHECK(!ran.run);
   }
}

// A CODE THE RUN CALLS DRAWS THE CHAIN'S `setup` THE FIRST TIME THE CHECK
// ENTERS IT (4.1): once for a code, however often it is called; not for
// the claim's own code, nor for a code that enters itself; after the code
// is found and before it is loaded. What is drawn is in what the run
// used and apart from what it counted.
TEST_CASE("A code a claim's code calls draws its setup once")
{
   AChain           chain;
   const ClaimDraws draws{.setup = 10'000, .page = 0};
   const auto       callee  = chain.storedChecker({}, nops(2));
   const auto       once    = chain.storedCaller(callee, 1);
   const auto       twice   = chain.storedCaller(callee, 2);
   const auto       through = chain.storedCaller(once, 1);
   const auto       own     = chain.storedChecker({}, callsItself);

   // (a page costs nothing here: the draws of this case are the setups.
   // The pages are counted all the same: one for each instance.)
   using Run = claim_gas::Run;
   // The claim's own code: none
   CHECK(kept(chain, callee, draws) == Run{.counted = 3 + accepts, .called = 0, .pages = 1});
   // One code called: one
   const std::uint64_t onceCounted = 1 + calls + answered + accepts + 3 + accepts;
   CHECK(kept(chain, once, draws) == Run{.counted = onceCounted, .called = 1, .pages = 2});
   // A second call to it: nothing more
   CHECK(kept(chain, twice, draws) ==
         Run{.counted = 1 + 2 * (calls + answered) + accepts + 2 * (3 + accepts),
             .called  = 1,
             .pages   = 2});
   // Two codes, one through the other: two
   CHECK(
       kept(chain, through, draws) ==
       Run{.counted = 2 * (1 + calls + answered + accepts) + 3 + accepts, .called = 2, .pages = 3});
   // A call of a code to itself: none
   {
      const auto ran = claimRunOf(chain, own, bytesOf(own), ample, draws);
      CHECK(ran.ended());
      CHECK(ran.run ==
            Run{.counted = handed + 2 * (1 + 3 + ifOp) + calls + nodeCall + hashBytes + accepts + 3,
                .called  = 0,
                .pages   = 1});
      CHECK(ran.calledCodes.empty());
   }
   // Which codes, by their hashes in the order the check first entered
   // them: a node's own pre-check remembers a run by them (4.5)
   CHECK(claimRunOf(chain, callee, {}, ample, draws).calledCodes.empty());
   CHECK(claimRunOf(chain, twice, {}, ample, draws).calledCodes ==
         std::vector<Checksum256>{callee});
   CHECK(claimRunOf(chain, through, {}, ample, draws).calledCodes ==
         std::vector<Checksum256>{once, callee});

   // THE SETUP IS IN THE LIMIT: `once` uses what it counts and one setup.
   // Given one more it ends with the one left; given exactly that it is
   // over; and given one less than the setup needs where the callee is
   // found (`before`: the caller's function, its eight arguments, the
   // `call`, the node's 500 and the 32 bytes), the run is over there, in
   // the node's words.
   const std::uint64_t whole = onceCounted + draws.setup;
   {
      const auto ran = claimRunOf(chain, once, {}, whole + 1, draws);
      CHECK(ran.ended());
      REQUIRE(ran.run);
      CHECK(ran.run->called == 1);
      CHECK(ran.left == 1);
   }
   CHECK(!claimRunOf(chain, once, {}, whole, draws).run);
   const std::uint64_t before = 1 + 8 + callOp + nodeCall + hashBytes;
   {
      const auto ran = claimRunOf(chain, once, {}, before + draws.setup - 1, draws);
      CHECK(ran.said == over);
      CHECK(!ran.run);
      CHECK(ran.left == 0);
   }

   // A CODE THE CHAIN DOES NOT HOLD DRAWS NOTHING: the call is refused
   // (V3) before the setup is drawn, whatever the run has left
   Checksum256 nowhere;
   nowhere.fill(9);
   const auto toNothing = chain.storedCaller(nowhere, 1);
   for (const std::uint64_t gas : {ample, before + 1})
   {
      INFO("given " << gas);
      const auto ran = claimRunOf(chain, toNothing, {}, gas, draws);
      CHECK(ran.said == callsNotHeld);
      REQUIRE(ran.run);
      CHECK(ran.run->counted == before);
      CHECK(ran.run->called == 0);
   }
}

// MEMORY IS PAID BY THE PAGE (4.1, "Memory"). For each 64 KiB page an
// instance of a check holds, the node draws the chain's page from the
// run: the pages its memory is made with before anything of it runs, the
// pages it grows by at its next call to the node and when the entry that
// grew it ends. Every instance of the check pays for its own; a second
// entry of an instance pays nothing for the pages already paid. A run
// that cannot pay is over its budget.
//
// The counts are by hand: the function (1), the body, and the accept
// (`accepts`); a grow is three operators (the constant, `memory.grow` at
// its weight of 32, `drop`) and costs nothing by its size in the engine's
// count.
TEST_CASE("The memory of a claim's code is paid by the page")
{
   using Run = claim_gas::Run;
   AChain                  chain;
   const ClaimDraws        draws{.setup = 400, .page = 100};
   constexpr std::uint64_t frame = 1 + accepts;
   constexpr std::uint64_t aGrow = 1 + 32 + 1;
   // (drop (memory.grow (i32.const BY)))
   auto grow = [](std::uint32_t by) { return i32c(by) + Code{0x40, 0x00} + dropped; };

   // THE PAGES IT IS MADE WITH: one, and three
   const auto one   = chain.storedChecker({}, {});
   const auto three = chain.storedChecker({.pages = 3}, {});
   CHECK(kept(chain, one, draws) == Run{.counted = frame, .called = 0, .pages = 1});
   CHECK(kept(chain, three, draws) == Run{.counted = frame, .called = 0, .pages = 3});
   // (from the run's gas, to the unit: its count and three pages)
   {
      const std::uint64_t whole = frame + 3 * draws.page;
      const auto          ran   = claimRunOf(chain, three, {}, whole + 1, draws);
      CHECK(ran.ended());
      REQUIRE(ran.run);
      CHECK(ran.run->pages == 3);
      CHECK(ran.left == 1);
      CHECK(!claimRunOf(chain, three, {}, whole, draws).run);
   }

   // THEY ARE DRAWN BEFORE ANYTHING OF THE MODULE RUNS. The function the
   // start section of this one names aborts (its function, two constants
   // and the call: 3 and `callOp`). A run that cannot pay the three pages
   // is the node's refusal, and the abort is never reached; one that can
   // pay them and those is refused by the abort.
   const auto abortsFirst = chain.storedChecker(
       {.begin = i32c(2) + i32c(2) + callOf(Import::abortMessage), .pages = 3}, {});
   {
      const auto ran = claimRunOf(chain, abortsFirst, {}, 3 * draws.page - 1, draws);
      CHECK(ran.said == over);
      CHECK(!ran.run);
      CHECK(ran.left == 0);
   }
   {
      const auto ran = claimRunOf(chain, abortsFirst, {}, 3 * draws.page + 3 + callOp + 1, draws);
      CHECK(ran.said == "no");
      CHECK(ran.run == Run{.counted = 3 + callOp, .called = 0, .pages = 3});
      CHECK(ran.left == 1);
   }

   // THE PAGES IT GROWS BY: made with one, grown by two. In the count the
   // grow is its three operators (34); the two pages are drawn at the
   // call to the node by which the code accepts.
   const auto          grows        = chain.storedChecker({.most = 4}, grow(2));
   const std::uint64_t growsCounted = frame + aGrow;
   CHECK(kept(chain, grows, draws) == Run{.counted = growsCounted, .called = 0, .pages = 3});
   // A RUN THAT GROWS AND CAN PAY THE COUNT BUT NOT THE PAGES IS REFUSED;
   // ONE UNIT MORE AND IT IS ACCEPTED. A limit is held by giving one more
   // than it (4.4): the run is over where nothing is left.
   {
      const std::uint64_t whole = growsCounted + 3 * draws.page;
      auto                under = [&](std::uint64_t limit)
      { return claimRunOf(chain, grows, {}, limit + 1, draws); };
      {
         const auto ran = under(whole);
         CHECK(ran.ended());
         CHECK(ran.run == Run{.counted = growsCounted, .called = 0, .pages = 3});
         CHECK(ran.left == 1);
      }
      // (one unit under: the pages are paid with the last unit, and
      // nothing is left)
      CHECK(!under(whole - 1).run);
      // (the count and the page it was made with, and all but one unit of
      // the two it grew by; and the count and the page it was made with,
      // and no more: the node refuses)
      for (const std::uint64_t limit : {whole - 2, growsCounted + draws.page})
      {
         INFO("under " << limit);
         const auto ran = under(limit);
         CHECK(ran.said == over);
         CHECK(!ran.run);
         CHECK(ran.left == 0);
      }
   }
   // (grown in the function the start section names: paid the same)
   const auto growsFirst = chain.storedChecker({.begin = grow(2), .most = 4}, {});
   CHECK(kept(chain, growsFirst, draws) ==
         Run{.counted = 1 + aGrow + frame, .called = 0, .pages = 3});
   // (a grow the memory's limit refuses adds no page)
   const auto refused = chain.storedChecker({.most = 2}, grow(2));
   CHECK(kept(chain, refused, draws).pages == 1);

   // THE PAGES AN ENTRY GREW BY ARE PAID WHEN IT ENDS, where it called
   // the node no more after the grow. This code accepts first and grows
   // by two then: the same count, the same three pages; one unit short of
   // the two pages, the run is over though the code accepted.
   // (ROWS OF THIS PROGRAM'S OWN, as the two blocks after it are: no row
   // of the Rust node is their twin.)
   const auto growsLast = chain.stored(checkerWith({.most = 4}, accepting + grow(2)));
   CHECK(kept(chain, growsLast, draws) == Run{.counted = growsCounted, .called = 0, .pages = 3});
   {
      const auto ran = claimRunOf(chain, growsLast, {}, growsCounted + 3 * draws.page - 1, draws);
      CHECK(ran.said == over);
      CHECK(!ran.run);
      CHECK(ran.left == 0);
      CHECK(ran.held == 3);
   }
   // HOWEVER IT ENDED. This code grows by two and aborts (the grow, two
   // constants and the call; an abort pays the node nothing): the run is
   // refused by the abort where it can pay the two pages, and is over its
   // budget where it is one unit short of them.
   const auto growsAndAborts = chain.stored(
       checkerWith({.most = 4}, grow(2) + i32c(2) + i32c(2) + callOf(Import::abortMessage)));
   {
      constexpr std::uint64_t counted = 1 + aGrow + 2 + callOp;
      {
         const auto ran =
             claimRunOf(chain, growsAndAborts, {}, counted + 3 * draws.page + 1, draws);
         CHECK(ran.said == "no");
         CHECK(ran.run == Run{.counted = counted, .called = 0, .pages = 3});
         CHECK(ran.left == 1);
      }
      {
         const auto ran =
             claimRunOf(chain, growsAndAborts, {}, counted + 3 * draws.page - 1, draws);
         CHECK(ran.said == over);
         CHECK(!ran.run);
         CHECK(ran.left == 0);
         CHECK(ran.held == 3);
      }
   }
   // A PRICE NO RUN CAN HOLD IS NOT PAID. With a page at 2^62, four pages
   // cost 2^64, more than the gas of a run can state. A run that can pay
   // one page and a thousand units is over its budget with nothing left,
   // wherever the four are drawn: where a code is made with them, at the
   // call to the node after a grow by them, and when the entry that grew
   // by them ends. (With the gate of grows the last two end at the grow.)
   {
      const ClaimDraws    dear{.setup = 400, .page = std::uint64_t{1} << 62};
      const std::uint64_t gas = dear.page + 1000;
      struct Row
      {
         const char* drawn;
         Checksum256 code;
      };
      for (const auto& [drawn, code] :
           {Row{"at making", chain.storedChecker({.pages = 4}, {})},
            Row{"at a call to the node", chain.storedChecker({.most = 8}, grow(4))},
            Row{"when the entry ends",
                chain.stored(checkerWith({.most = 8}, accepting + grow(4)))}})
      {
         INFO("drawn " << drawn);
         const auto ran = claimRunOf(chain, code, {}, gas, dear);
         CHECK(ran.said == over);
         CHECK(!ran.run);
         CHECK(ran.left == 0);
      }
   }

   // EVERY INSTANCE OF THE CHECK PAYS FOR ITS OWN: this code (one page)
   // calls a code of three pages.
   const auto callsThree = chain.storedCaller(three, 1);
   CHECK(kept(chain, callsThree, draws) ==
         Run{.counted = 1 + calls + answered + accepts + frame, .called = 1, .pages = 4});
   // (what it draws: its count, the callee's setup, and the four pages)
   {
      const std::uint64_t whole =
          1 + calls + answered + accepts + frame + draws.setup + 4 * draws.page;
      const auto ran = claimRunOf(chain, callsThree, {}, whole + 1, draws);
      CHECK(ran.ended());
      CHECK(ran.left == 1);
      CHECK(!claimRunOf(chain, callsThree, {}, whole, draws).run);
   }

   // WHAT A CALLER GREW BY IS DRAWN AT ITS CALL, BEFORE ITS CALLEE IS
   // GIVEN THE GAS. This caller (made with one page) grows by two and
   // calls the code that grows by two: six pages in all.
   const auto growsAndCalls =
       chain.storedChecker({.holds = grows, .most = 4}, grow(2) + callAndDrop(at2048, itsMethod));
   {
      const std::uint64_t counted = 1 + aGrow + calls + answered + accepts + growsCounted;
      const std::uint64_t whole   = counted + draws.setup + 6 * draws.page;
      const auto          ran     = claimRunOf(chain, growsAndCalls, {}, whole + 1, draws);
      CHECK(ran.ended());
      CHECK(ran.run == Run{.counted = counted, .called = 1, .pages = 6});
      CHECK(ran.left == 1);
      CHECK(ran.held == 6);
   }
   // Where the two pages are drawn shows in what is left for the callee.
   // This caller grows by two and calls the code of one page. Up to its
   // callee's setup the run needs: the caller's page, its function, the
   // grow, the eight constants and the `call` of the call, THE TWO PAGES
   // IT GREW BY, the node's call, the hash the node reads, and the setup.
   // One unit under that the setup cannot be paid and no instance of the
   // callee is made: the check holds the caller's three pages. With that
   // the setup is paid with the last unit, the callee's page cannot be,
   // and the check holds four. (A node that drew the two pages when the
   // caller's entry ends would make the callee in both.)
   const auto growsAndCallsOne =
       chain.storedChecker({.holds = one, .most = 4}, grow(2) + callAndDrop(at2048, itsMethod));
   {
      const std::uint64_t toSetup =
          draws.page + 1 + aGrow + 8 + callOp + 2 * draws.page + nodeCall + hashBytes + draws.setup;
      using Row = std::pair<std::uint64_t, std::uint64_t>;
      for (const auto& [gas, pages] : {Row{toSetup - 1, 3}, Row{toSetup, 4}})
      {
         INFO("given " << gas);
         const auto ran = claimRunOf(chain, growsAndCallsOne, {}, gas, draws);
         CHECK(ran.said == over);
         CHECK(!ran.run);
         CHECK(ran.left == 0);
         CHECK(ran.held == pages);
      }
   }

   // A SECOND ENTRY OF AN INSTANCE PAYS NOTHING FOR THE PAGES ALREADY
   // PAID, and pays for what it grows by. This callee is made with one
   // page and grows by one each time it is entered: called twice, it
   // holds three, and with the caller's one the check holds four.
   const auto growsEach  = chain.storedChecker({.most = 4}, grow(1));
   const auto callsTwice = chain.storedCaller(growsEach, 2);
   CHECK(kept(chain, callsTwice, draws) ==
         Run{.counted = 1 + 2 * (calls + answered) + accepts + 2 * (frame + aGrow),
             .called  = 1,
             .pages   = 4});
   // An instance entered again while its first entry waits (a code that
   // calls itself, by the hash it is handed as its arguments) pays for
   // what that entry grew by: the first entry is the function, four
   // operators that look at the method (three and the `if`), those of
   // the call and the accept; the second the function, the four, the
   // three operators of the grow (34) and `return`.
   //   (if (i64.eq (local.get $method) (i64.const 1))
   //     (then (drop (memory.grow (i32.const 1))) (return)))
   const auto growsInside =
       chain.storedChecker({.most = 4}, itsMethod + i64c(1) + Code{0x51, 0x04, 0x40} + grow(1) +
                                            Code{0x0f, 0x0b} + callAndDrop(atArguments, i64c(1)));
   {
      const auto ran = claimRunOf(chain, growsInside, bytesOf(growsInside), ample, draws);
      CHECK(ran.ended());
      CHECK(ran.run == Run{.counted = handed + 2 * (1 + 3 + ifOp) + calls + nodeCall + hashBytes +
                                      accepts + aGrow + 1,
                           .called  = 0,
                           .pages   = 2});
   }

   // A PAGE IS A QUARTER OF THE SETUP, ROUNDED DOWN: under a setup of 3
   // it costs nothing, and the pages are counted all the same.
   const auto free = ClaimDraws::of(claim_gas::Pair{.limit = 1 << 20, .setup = 3});
   CHECK(free == ClaimDraws{.setup = 3, .page = 0});
   {
      const auto ran = claimRunOf(chain, grows, {}, growsCounted + 1, free);
      CHECK(ran.ended());
      REQUIRE(ran.run);
      CHECK(ran.run->pages == 3);
      CHECK(ran.left == 1);
   }
   // (and the default pair's page: 250,000)
   CHECK(ClaimDraws::of(claim_gas::defaultPair) == ClaimDraws{.setup = 1'000'000, .page = 250'000});
}

// THE NUMBER THE NODE DRAWS BY BEFORE AN INSTANCE IS MADE IS WHAT THE
// INSTANCE THEN HAS. The number is the engine library's, of the module
// the node's own cache of the engines of a claim's run compiled (the
// compile that counts by the node's table, and no plain one), and it is
// asked before there is an instance.
//
// WHAT THE INSTANCE HAS: each code here asks its own memory how many
// pages it has (`memory.size`) and accepts where that is the number it
// was written with, and in no other case. A run that can pay is accepted
// by the code that expects the memory's number, the code that expects
// one more does not accept, and the node has counted that many pages in
// all and no more.
//
// WHAT THE NODE DREW BY AT MAKING. Of an instance that exists the node
// counts every page its memory has, at its next call to the node and
// when its entry ends, whatever the number at making was: so that number
// shows only where no instance is made.
// - A run given less than ONE page costs. If the number is one or more
//   the draw at making fails, nothing is made, and the pages the node has
//   counted are that number.
// - A module of the same memory whose instance cannot be made: one of
//   its data segments lies beyond its memory, which no rule of admission
//   looks at and the engine refuses where it makes the instance. Given
//   far more than it needs, the run has paid for the pages and for
//   nothing else, and the pages the node has counted are that number.
//
// A CASE OF THIS PROGRAM'S OWN: no row of the Rust node is its twin.
TEST_CASE("The pages a claim's code is charged for at making are those its instance has")
{
   AChain            chain;
   const ClaimDraws  draws{.setup = 400, .page = 100};
   const std::string notAccepted = "the claim's code did not accept the proof";
   // (if (i32.ne (memory.size) (i32.const PAGES)) (then (return)))
   auto expects = [](std::uint32_t pages)
   { return Code{0x3f, 0x00} + i32c(pages) + Code{0x47, 0x04, 0x40, 0x0f, 0x0b}; };
   struct Memory
   {
      std::uint32_t                pages;
      std::optional<std::uint32_t> most;
   };
   for (const auto& [pages, most] :
        {Memory{1, {}}, Memory{3, {}}, Memory{3, 8}, Memory{8, 8}, Memory{2, 4}})
   {
      INFO("a memory of " << pages << " pages" << (most ? " that may grow" : ""));
      const Items memory{.pages = pages, .most = most};
      const auto  code = chain.storedChecker(memory, expects(pages));
      // WHAT THE INSTANCE HAS
      {
         const auto ran = claimRunOf(chain, code, {}, ample, draws);
         CHECK(ran.said == itEnded);
         REQUIRE(ran.run);
         CHECK(ran.run->pages == pages);
         CHECK(ran.held == pages);
      }
      {
         const auto other = chain.storedChecker(memory, expects(pages + 1));
         const auto ran   = claimRunOf(chain, other, {}, ample, draws);
         CHECK(ran.said == notAccepted);
         CHECK(ran.held == pages);
      }
      // WHAT THE NODE DREW BY AT MAKING
      // (given one unit less than one page costs, and one unit less than
      // they all cost)
      for (const std::uint64_t gas : {draws.page - 1, pages * draws.page - 1})
      {
         INFO("given " << gas);
         const auto ran = claimRunOf(chain, code, {}, gas, draws);
         CHECK(ran.said == over);
         CHECK(!ran.run);
         CHECK(ran.held == pages);
         CHECK(ran.left == 0);
      }
      // (no instance: the byte of this data segment is the first beyond
      // the memory)
      {
         Items beyond      = memory;
         beyond.byteAt     = pages * static_cast<std::uint32_t>(claim_draws::pageBytes);
         const auto unmade = chain.storedChecker(beyond, expects(pages));
         const auto ran    = claimRunOf(chain, unmade, {}, ample, draws);
         INFO("the run said: " << ran.said);
         CHECK(!ran.ended());
         CHECK(ran.said != over);
         CHECK(ran.said != notAccepted);
         CHECK(ran.held == pages);
         CHECK(ample - ran.left == pages * draws.page);
         CHECK(ran.run == claim_gas::Run{.counted = 0, .called = 0, .pages = pages});
      }
   }
}

// WHAT THE NODE TAKES FOR ITS CALLS IS THE RECORDED RULE: the member `node`
// of doc/consensus/vectors/claim-gas-costs.json, which the Rust node
// program writes from its own constants.
TEST_CASE("What the node takes of a claim's run is what the vectors record")
{
   std::ifstream in{PSIBASE_CLAIM_GAS_COST_VECTORS, std::ios::binary};
   REQUIRE(in);
   const std::string   text{std::istreambuf_iterator<char>{in}, {}};
   rapidjson::Document file;
   file.Parse(text.data(), text.size());
   REQUIRE(!file.HasParseError());
   REQUIRE(file.HasMember("node"));
   const auto& node = file["node"];
   REQUIRE(node.IsObject());
   std::map<std::string, std::uint64_t> recorded;
   for (const auto& member : node.GetObject())
   {
      REQUIRE(member.value.IsUint64());
      recorded.emplace(member.name.GetString(), member.value.GetUint64());
   }
   // (every name the file has: one more is one more rule)
   const std::map<std::string, std::uint64_t> here{
       {"call", claim_draws::call},
       {"byteCopied", claim_draws::byteCopied},
       {"byteHashed", claim_draws::byteHashed},
       {"pagesASetup", claim_gas::pagesASetup},
       {"pageBytes", claim_draws::pageBytes},
   };
   CHECK(recorded == here);
}

// THE STORED P-384 CHECKER COUNTS, TO THE UNIT, WHAT THE RUST NODE PROGRAM
// PINNED (rust/node/psinode-native/tests/claim_gas_checkers.rs:
// what_the_stored_checkers_use, its line "P-384 verifySys" and the last
// row of its table PINNED). The inputs are that test's, read where they
// lie: the module the Rust tests store for verify-384
// (PSIBASE_VERIFY_384_WASM) and the vectors of verify-384's signer
// (PSIBASE_P384_SIGNER_VECTORS: for each a key, the 32 bytes that were
// signed and the proof, in hexadecimal). Accepted: the first vector.
// Refused: its key and its proof over what the second vector's key signed.
//
// THE CHECK IS RUN AS THAT TEST RUNS IT: in a context of the mode verify,
// by the action the library forms for a claim (makeVerify), counted under
// the default pair with far more gas than it uses; and, where it was
// accepted, once more in the same context, on the instance the first run
// made. NOT THROUGH THE CHECK OF A TRANSACTION'S PROOFS: that hands a
// claim's code the id of its transaction, and no transaction has the id a
// vector's key signed.
TEST_CASE("The stored P-384 checker counts what the Rust node program pinned")
{
   // What the Rust test pins for this module: an accepted check with the
   // instance's `start`, the same check on the instance once made, and a
   // refused check; each with its calls to the node and without the pages
   constexpr std::uint64_t accepted      = 127'950'060;
   constexpr std::uint64_t onItsInstance = 127'943'891;
   constexpr std::uint64_t refused       = 127'944'644;
   // The 64 KiB pages the check's instance holds when the check ends:
   // the one page its memory is made with, a check grows none (the Rust
   // test pins it too, in its PAGES). And so what the node draws for the
   // accepted check in all, the count and a page under the default pair
   // (the builders' text, 4.1)
   constexpr std::uint64_t pages = 1;
   constexpr std::uint64_t inAll = 128'200'060;

   const auto fileOf = [](const char* path)
   {
      std::ifstream in{path, std::ios::binary};
      REQUIRE(in);
      return std::vector<char>{std::istreambuf_iterator<char>{in}, {}};
   };
   const auto code = fileOf(PSIBASE_VERIFY_384_WASM);
   REQUIRE(code.size() == 206'524);
   const auto          text = fileOf(PSIBASE_P384_SIGNER_VECTORS);
   rapidjson::Document file;
   file.Parse(text.data(), text.size());
   REQUIRE(!file.HasParseError());
   REQUIRE(file.HasMember("verifier"));
   REQUIRE(file["verifier"].IsString());
   REQUIRE(std::string{file["verifier"].GetString()} == "verify-384");
   REQUIRE(file.HasMember("vectors"));
   const auto& vectors = file["vectors"];
   REQUIRE(vectors.IsArray());
   REQUIRE(vectors.Size() == 8);
   // The bytes a member of a vector stands for
   const auto of = [&](rapidjson::SizeType vector, const char* member)
   {
      REQUIRE(vectors[vector].IsObject());
      REQUIRE(vectors[vector].HasMember(member));
      const auto& value = vectors[vector][member];
      REQUIRE(value.IsString());
      const std::string_view digits{value.GetString(), value.GetStringLength()};
      REQUIRE(digits.size() % 2 == 0);
      std::vector<char> bytes;
      for (std::size_t i = 0; i < digits.size(); i += 2)
      {
         unsigned   byte  = 0;
         const auto first = digits.data() + i;
         const auto read  = std::from_chars(first, first + 2, byte, 16);
         REQUIRE(read.ec == std::errc{});
         REQUIRE(read.ptr == first + 2);
         bytes.push_back(static_cast<char>(byte));
      }
      return bytes;
   };
   const auto signedBy = [&](rapidjson::SizeType vector)
   {
      const auto bytes = of(vector, "txid");
      REQUIRE(bytes.size() == 32);
      Checksum256 hash;
      std::memcpy(hash.data(), bytes.data(), bytes.size());
      return hash;
   };
   const auto key   = of(0, "publicKey");
   const auto proof = of(0, "proof");

   AChain chain;
   // (stored under version 1, as the Rust test's first block stores it; a
   // code named by its hash is run alike whatever version its row is
   // under)
   const auto row = codeRowOfModule(code, 0, 1);
   chain.block->db.kvPut(row.db, row.key(), row);
   const Claim claim{.verifier = row.codeHash, .rawData = key};
   const auto  draws = ClaimDraws::of(claim_gas::defaultPair);

   // One check of what `hash` is: what it ended with and answered, all
   // the node drew for it, the pages its instance held, the codes it
   // called, the run that is kept; and what the same check drew on the
   // instance once made, where the first was accepted
   struct Checked
   {
      std::string                   said;
      std::vector<char>             answer;
      std::uint64_t                 drawn  = 0;
      std::uint64_t                 held   = 0;
      std::size_t                   called = 0;
      std::optional<claim_gas::Run> run;
      std::optional<std::uint64_t>  again;
   };
   const auto check = [&](const Checksum256& hash)
   {
      SignedTransaction  none;
      TransactionTrace   trace;
      TransactionContext context{*chain.block, none, trace, DbMode::verify()};
      context.countClaim(ample, draws);
      const Action action = makeVerify(hash, claim, proof);
      Checked      checked;
      checked.said =
          saidBy([&] { context.execNonTrxAction(0, action, trace.actionTraces.emplace_back()); });
      REQUIRE(context.fuel);
      checked.drawn  = ample - *context.fuel;
      checked.held   = context.claimPages;
      checked.called = context.claimCalledCodes.size();
      checked.run    = context.claimRun();
      if (checked.said == itEnded)
      {
         checked.answer   = trace.actionTraces.back().rawRetval;
         context.fuel     = ample;
         const auto again = saidBy(
             [&] { context.execNonTrxAction(0, action, trace.actionTraces.emplace_back()); });
         REQUIRE(again == itEnded);
         REQUIRE(context.fuel);
         checked.again = ample - *context.fuel;
      }
      return checked;
   };

   // ACCEPTED, the first check of the module in this process (which
   // compiles it or finds it compiled) and one after it: the same count
   for (int time = 0; time < 2; ++time)
   {
      INFO("accepted, time " << time);
      const auto good = check(signedBy(0));
      CHECK(good.said == itEnded);
      CHECK(good.answer == std::vector<char>{1});
      // (the checker calls no other code: nothing but pages is drawn
      // beside the count)
      CHECK(good.called == 0);
      CHECK(good.held == pages);
      CHECK(good.drawn - good.held * draws.page == accepted);
      CHECK(good.drawn == inAll);
      CHECK(good.run == claim_gas::Run{.counted = accepted, .called = 0, .pages = pages});
      // (on the instance once made: no `start` of the instance, and no
      // page drawn)
      CHECK(good.again == std::optional{onItsInstance});
   }
   // REFUSED: no signature over what another key signed
   {
      const auto bad = check(signedBy(1));
      CHECK(bad.said == "signature invalid");
      CHECK(bad.called == 0);
      CHECK(bad.held == pages);
      CHECK(bad.drawn - bad.held * draws.page == refused);
   }
}
