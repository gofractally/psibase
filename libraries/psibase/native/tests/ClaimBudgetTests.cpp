// THE BUDGET OF A TRANSACTION'S PROOFS, HELD BY WHAT EACH CLAIM'S RUN USED
// (doc/consensus/claims-build.md, 4.3: B3, B4 and "What a check costs a
// node"; 4.5), through the one check every door asks
// (BlockContext::verifyProofs) and a node's own pre-check of a pushed
// transaction asks (BlockContext::checkPushed). What is asked before any
// run is BeforeRunsTests'; what a run counts, by the node's own functions,
// is ClaimRunCountTests'.
//
// 1. The code of these rows uses what its proof says, to the unit.
// 2. The cases `budget` of doc/consensus/vectors/claim-gas.json: on a
//    chain whose pair is the case's, a transaction that states the case's
//    budget and has a claim for each run of the case, whose code uses
//    exactly what the case says the run used. The check answers the
//    file's outcome in the file's words, and what each run used.
// 3. The checks in their order, and what a run is held to: to the unit,
//    by its count and the pages of its instance; the runs together; a
//    run with nothing left is over whatever else it did.
// 4. The work a node does for the proofs of one transaction is within
//    the budget it states: a run is given what the runs before it left
//    and one unit more, and the first that cannot end in that ends the
//    check.
// 5. A node's own pre-check of a pushed transaction is held to the same.
// 6. The pair a run is held to is the one in force at the block the
//    transaction names.
// 7. A node's own time limit is told apart: it says nothing of the
//    budget.
// 8. What the check of a transaction's proofs left is handed to the run
//    of the transaction (4.2, G6): a transaction that changes the claim
//    gas pair is held to the pair it writes, by the runs of its own
//    claims.
// 9. A node that applies a block checks all the proofs of each of its
//    transactions under the transaction's budget, and hands what each
//    check left to the run of the block's transactions.
// 10. The run of a block's transactions takes what the checks left by
//    position: each transaction its own.
//
// NOT YET (doc/consensus/cpp-follows.md): a claim taken by the token of a
// pre-check. Such a claim is held to the budget by what its run used,
// which only a process that remembers the run knows, and this program
// remembers no run. A check that is handed tokens runs every claim (5).
//
// The modules are assembled by hand, operator for operator the modules
// the Rust tests write as text, and the counts are the same numbers.
//
// The Rust node's rows (rust/node/psinode-native/tests/native_functions.rs):
// the_checker_of_the_budget_tests_counts_what_its_proof_says,
// a_transactions_proofs_are_held_to_its_budget_as_the_vectors_say,
// the_checks_of_a_transactions_budget_are_made_in_their_order,
// the_work_for_a_transactions_proofs_is_within_the_budget_it_states,
// a_pushed_transactions_pre_check_is_held_to_the_budget_it_states (as far
// as a check that takes no token goes; how the tokens reach a check is
// BeforeRunsTests') and
// a_transaction_is_held_to_the_pair_in_force_at_the_block_it_names,
// a_change_of_the_claim_gas_pair_is_held_to_the_proofs_of_its_transaction
// and a_node_that_applies_a_block_holds_its_transactions_to_their_budgets
// (but for its node that takes the producers' word for the proofs: no
// node of this program is one). Rows 7 and 10 have no Rust row.
//
// Rows 8 to 10 are on a chain that runs its transactions: a first block
// with a `transact` that runs the script a transaction holds and the
// conformance service (rust/node/conformance; its committed module is
// run as it is, PSIBASE_CONFORMANCE_WASM), which writes the row.
#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/Failure.hpp>
#include <psibase/NativeFunctions.hpp>
#include <psibase/Prover.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/claims.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>
#include <psio/pssz.hpp>

#include <rapidjson/document.h>
#include <catch2/catch_test_macros.hpp>

#include <algorithm>
#include <array>
#include <charconv>
#include <chrono>
#include <cstdint>
#include <fstream>
#include <functional>
#include <iterator>
#include <memory>
#include <optional>
#include <ostream>
#include <set>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

using namespace psibase;

// (so that a row that fails says what it was answered)
template <>
struct Catch::StringMaker<BlockContext::ClaimWork>
{
   static std::string convert(const BlockContext::ClaimWork& work)
   {
      return "{runs " + std::to_string(work.runs) + ", units " + std::to_string(work.units) + "}";
   }
};
template <>
struct Catch::StringMaker<claim_gas::Run>
{
   static std::string convert(const claim_gas::Run& run)
   {
      return "{counted " + std::to_string(run.counted) + ", called " + std::to_string(run.called) +
             ", pages " + std::to_string(run.pages) + "}";
   }
};

namespace
{
   // The words of the table (4.3) and of a claim's run, written out: the
   // test holds the node to the text, not to its own constants.
   const std::string over         = "a run is over the budget";
   const std::string together     = "the runs together are over the budget";
   const std::string underSetup   = "the budget is under the setup of its claims";
   const std::string noClaim      = "a transaction with no claim states the budget 0";
   const std::string blockNotHeld = "the transaction names a block this chain does not hold";
   const std::string sizes        = "proofs and claims must have same size";
   const std::string namesNoCode  = "a transaction's claim names no code";
   const std::string notAccepted  = "the claim's code did not accept the proof";
   const std::string timedOut     = "transaction timed out";

   // The node's cause codes (doc/consensus/host-api.json, `causes`); 0 is
   // a service's own abort
   constexpr int causeService = 0;
   constexpr int causeTimeout = 1;
   constexpr int causeGas     = 6;
   constexpr int causeNode    = 12;

   // THE COUNTS, BY HAND (4.1): one for each operator but those that weigh
   // more, one for each function of the module that begins to run; and
   // what the node takes for a call.
   constexpr std::uint64_t nodeCall = 500;
   constexpr std::uint64_t callOp   = 64;
   constexpr std::uint64_t brIf     = 4;
   constexpr std::uint64_t loadOp   = 16;
   constexpr std::uint64_t fillOp   = 128;
   // By which a code of these tests accepts: two constants, the `call` of
   // `setRetval`, what a call to the node costs and the one byte 01
   constexpr std::uint64_t accepts = 2 + callOp + nodeCall + 1;
   // (drop (memory.grow (i32.const n))): the constant, `memory.grow` at
   // its weight of 32, and `drop`
   constexpr std::uint64_t aGrow = 1 + 32 + 1;
   // What the burner uses besides what its proof asks for, where it is
   // handed arguments and accepts: its `psibase_alloc` (2), its function
   // (1), reading the number (6 operators at 1 and the load), `block` and
   // `loop` (2), the test that ends the loop (3 operators at 1 and the
   // `br_if`), the last fill's operators (4 at 1 and the fill at 128), and
   // the accept.
   constexpr std::uint64_t burnerFixed =
       2 + 1 + (6 + loadOp) + 1 + 1 + (3 + brIf) + (4 + fillOp) + accepts;
   // The same for one that aborts in place of accepting: its two
   // constants and its `call` are counted as those of the accept are, and
   // the abort costs nothing at the node, neither the 500 nor the byte.
   constexpr std::uint64_t burnerAborts = burnerFixed - (nodeCall + 1);
   static_assert(burnerFixed == 733);

   // The default pair's page: a quarter of its setup
   constexpr std::uint64_t page = 250'000;
   static_assert(claim_gas::page(claim_gas::defaultSetup) == page);

   // What a run is given where the test wants to know what it uses
   constexpr std::uint64_t ample = std::uint64_t{1} << 40;

   // What something was refused with and the node's cause for it, or
   // nothing (it was taken). A refusal whose place gave no cause is the
   // node's (12), as a trace says it.
   struct Said
   {
      std::optional<std::string> words;
      int                        cause = 0;
      Said()                           = default;
      Said(std::string words, int cause) : words{std::move(words)}, cause{cause} {}
      friend bool          operator==(const Said&, const Said&) = default;
      friend std::ostream& operator<<(std::ostream& os, const Said& said)
      {
         if (!said.words)
            return os << "taken";
         return os << "refused (" << said.cause << "): " << *said.words;
      }
   };
   const Said taken{};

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
   // The two functions a module of these tests imports, by their indexes
   const Code setRetval{0x10, 0};
   const Code abortMessage{0x10, 1};
   // The three operators by which a code accepts: the byte 01 its memory
   // holds at 0 is what it returns
   const Code accepting = i32c(0) + i32c(1) + setRetval;
   // By which it refuses: the byte 00 its memory holds at 1
   const Code refusing = i32c(1) + i32c(1) + setRetval;
   // By which it aborts with "no", which its memory holds at 2
   const Code aborting = i32c(2) + i32c(2) + abortMessage;
   // (loop $again (br $again))
   const Code forEver{0x03, 0x40, 0x0c, 0x00, 0x0b};
   // `call`, the third function a module imports that has it
   // (Parts::calls)
   const Code callsNode{0x10, 2};
   // The code whose hash the module holds at 2048 (Parts::names), called
   // by the caller's own method and with no arguments, the answer
   // dropped: ten operators (eight arguments, `call`, `drop`)
   //   (drop (call $call (i64.const 0) (i64.const 0) (local.get $method)
   //     (i32.const 2048) (i32.const 32) (i64.const 0) (i32.const 512)
   //     (i32.const 16)))
   const Code callsTheHash = i64c(0) + i64c(0) + Code{0x20, 2} + i32c(2048) + i32c(32) + i64c(0) +
                             i32c(512) + i32c(16) + callsNode + Code{0x1a};

   // More of a module than its `called`
   struct Parts
   {
      // (func $begin BODY) (start $begin)
      std::optional<Code> begin;
      // (func (export "start") (param i64) BODY)
      std::optional<Code> start;
      // (memory (export "memory") 1 MOST)
      std::optional<std::uint32_t> most;
      // (local i64) of `called`
      bool local = false;
      // (import "env" "call"
      //   (func (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
      bool calls = false;
      // (data (i32.const 2048) HASH): the hash of a code it calls
      std::optional<Checksum256> names;
   };

   //   (module
   //     (import "env" "setRetval" (func (param i32 i32)))
   //     (import "env" "abortMessage" (func (param i32 i32)))
   //     (import "env" "call"                (where PARTS say it calls)
   //       (func (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
   //     (memory (export "memory") 1)        (or with a most, as PARTS say)
   //     (data (i32.const 0) "\01\00no")
   //     (data (i32.const 2048) HASH)        (where PARTS name a code)
   //     (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
   //     PARTS
   //     (func (export "called") (param i64 i64 i64 i32 i32) BODY))
   Module moduleOf(const Parts& parts, const Code& body)
   {
      constexpr unsigned char i32 = 0x7f, i64 = 0x7e;
      Module                  module{0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00};
      // types: 0 setRetval's and abortMessage's, 1 psibase_alloc's,
      // 2 $begin's, 3 the export start's, 4 called's; and 5 `call`'s,
      // where the module imports it
      Module types{static_cast<unsigned char>(parts.calls ? 6 : 5)};
      types.insert(types.end(), {0x60, 2, i32, i32, 0});
      types.insert(types.end(), {0x60, 1, i32, 1, i32});
      types.insert(types.end(), {0x60, 0, 0});
      types.insert(types.end(), {0x60, 1, i64, 0});
      types.insert(types.end(), {0x60, 5, i64, i64, i64, i32, i32, 0});
      if (parts.calls)
         types.insert(types.end(), {0x60, 8, i64, i64, i64, i32, i32, i64, i32, i32, 1, i64});
      section(module, 1, types);
      // The functions a module imports come first: two, or three
      const auto imported = static_cast<unsigned char>(parts.calls ? 3 : 2);
      Module     imports{imported};
      for (const std::string_view name : {"setRetval", "abortMessage"})
      {
         named(imports, "env");
         named(imports, name);
         imports.insert(imports.end(), {0, 0});
      }
      if (parts.calls)
      {
         named(imports, "env");
         named(imports, "call");
         imports.insert(imports.end(), {0, 5});
      }
      section(module, 2, imports);

      // The functions after the imports, in the order of the text:
      // psibase_alloc (the first after them), $begin, the export start,
      // called
      struct Function
      {
         unsigned char type;
         bool          local;
         Code          body;
      };
      std::vector<Function> functions;
      functions.push_back({1, false, i32c(1024)});
      std::optional<unsigned char> begin, start;
      if (parts.begin)
      {
         begin = static_cast<unsigned char>(imported + functions.size());
         functions.push_back({2, false, *parts.begin});
      }
      if (parts.start)
      {
         start = static_cast<unsigned char>(imported + functions.size());
         functions.push_back({3, false, *parts.start});
      }
      const auto called = static_cast<unsigned char>(imported + functions.size());
      functions.push_back({4, parts.local, body});
      Module declared{static_cast<unsigned char>(functions.size())};
      for (const auto& function : functions)
         declared.push_back(function.type);
      section(module, 3, declared);
      // one memory, of one page
      Module memory{1, static_cast<unsigned char>(parts.most ? 1 : 0), 1};
      if (parts.most)
         uleb(memory, *parts.most);
      section(module, 5, memory);
      Module exports{static_cast<unsigned char>(start ? 4 : 3)};
      named(exports, "memory");
      exports.insert(exports.end(), {2, 0});
      named(exports, "psibase_alloc");
      exports.insert(exports.end(), {0, imported});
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
         // (its locals, the operators, `end`)
         const Module locals = function.local ? Module{1, 1, i64} : Module{0};
         uleb(code, locals.size() + function.body.size() + 1);
         code.insert(code.end(), locals.begin(), locals.end());
         code.insert(code.end(), function.body.begin(), function.body.end());
         code.push_back(0x0b);
      }
      section(module, 10, code);
      Module data{static_cast<unsigned char>(parts.names ? 2 : 1), 0};
      constant(data, 0x41, 0);
      data.insert(data.end(), {0x0b, 4, 1, 0, 'n', 'o'});
      if (parts.names)
      {
         data.push_back(0);
         constant(data, 0x41, 2048);
         data.insert(data.end(), {0x0b, 32});
         data.insert(data.end(), parts.names->begin(), parts.names->end());
      }
      section(module, 11, data);
      return module;
   }
   // A checker whose `called` is `body`, and nothing more
   Module checker(const Code& body)
   {
      return moduleOf({}, body);
   }

   // A CHECKER THAT USES WHAT ITS PROOF SAYS (the Rust tests'
   // `burner_with`): the last 8 bytes of its arguments (of the packed
   // arguments of a claim's run, the last 8 bytes of the proof) are a
   // number `n`, and its run counts `burnerFixed` and exactly `n` more
   // before it accepts (or aborts with "no": `accept` false). A whole turn
   // of its loop is 32,768 units: 11 operators at 1, the `br_if` at 4, a
   // fill at 128 and its 32,625 bytes; what is left under a turn is one
   // fill of that many bytes. `grows`: it first grows its memory, made
   // with one page, by so many (`aGrow` more).
   //
   //   (memory (export "memory") 1 8)
   //   (func (export "called") (param i64 i64 i64) (param $args i32) (param $len i32)
   //     (local $n i64)
   //     (drop (memory.grow (i32.const GROWS)))            ;; where it grows
   //     (local.set $n
   //       (i64.load align=1
   //         (i32.sub (i32.add (local.get $args) (local.get $len)) (i32.const 8))))
   //     (block $done
   //       (loop $more
   //         (br_if $done (i64.lt_u (local.get $n) (i64.const 32768)))
   //         (memory.fill (i32.const 4096) (i32.const 0) (i32.const 32625))
   //         (local.set $n (i64.sub (local.get $n) (i64.const 32768)))
   //         (br $more)))
   //     (memory.fill (i32.const 4096) (i32.const 0) (i32.wrap_i64 (local.get $n)))
   //     (call $setRetval (i32.const 0) (i32.const 1)))    ;; or the abort
   Module burner(std::uint32_t grows = 0, bool accept = true)
   {
      // ($n is the sixth local: after the five words `called` is entered
      // with)
      const Code n{0x20, 5}, setN{0x21, 5};
      const Code turn = i64c(32768);
      const Code fill{0xfc, 0x0b, 0x00};
      Code       body;
      if (grows)
         body = i32c(grows) + Code{0x40, 0x00, 0x1a};
      body = body + Code{0x20, 3, 0x20, 4, 0x6a} + i32c(8) + Code{0x6b, 0x29, 0x00, 0x00} + setN;
      body = body + Code{0x02, 0x40, 0x03, 0x40};
      body = body + n + turn + Code{0x54, 0x0d, 0x01};
      body = body + i32c(4096) + i32c(0) + i32c(32625) + fill;
      body = body + n + turn + Code{0x7d} + setN;
      body = body + Code{0x0c, 0x00, 0x0b, 0x0b};
      body = body + i32c(4096) + i32c(0) + n + Code{0xa7} + fill;
      body = body + (accept ? accepting : aborting);
      return moduleOf({.most = 8, .local = true}, body);
   }

   // The id of block `number`: its number is its first 4 bytes
   Checksum256 idOfBlock(std::uint32_t number)
   {
      Checksum256 id;
      id.fill(0x5a);
      id[0] = static_cast<std::uint8_t>(number >> 24);
      id[1] = static_cast<std::uint8_t>(number >> 16);
      id[2] = static_cast<std::uint8_t>(number >> 8);
      id[3] = static_cast<std::uint8_t>(number);
      return id;
   }
   // The slot of the record of recent blocks that holds block 128, and one
   // that holds nothing
   constexpr std::uint8_t  held       = 3;
   constexpr std::uint8_t  unheld     = 100;
   constexpr std::uint32_t heldNumber = 128;

   // A CHAIN: a state that holds code a claim can name, a context on it
   // that is active, and one block in the record of recent blocks. Its
   // pair is the rule's default until a test writes another by hand.
   struct AChain
   {
      SharedDatabase                 database = temporaryDatabase();
      SharedState                    shared{database, WasmCache{16}};
      std::unique_ptr<SystemContext> system = shared.getSystemContext();
      std::optional<BlockContext>    block;

      AChain()
      {
         ExecutionContext::registerHostFunctions();
         block.emplace(*system, database.getHead(), database.createWriter(), true);
         block->active = true;
         holdBlock(held, heldNumber);
      }
      ~AChain()
      {
         block.reset();
         shared.addSystemContext(std::move(system));
      }

      // (by the test's own hand, as no service could)
      void holdBlock(std::uint8_t slot, std::uint32_t number)
      {
         RecentBlockRow row{.slot = slot, .blockId = idOfBlock(number)};
         block->db.kvPut(row.db, row.key(), row);
      }
      // The chain's pair is `pair` from block `since` on, and the default
      // one before
      void holdPair(const claim_gas::Pair& pair, std::uint32_t since = heldNumber)
      {
         const ClaimGasRow row{.limit         = pair.limit,
                               .setup         = pair.setup,
                               .previousLimit = claim_gas::defaultLimit,
                               .previousSetup = claim_gas::defaultSetup,
                               .changeBlock   = since};
         block->db.kvPut(row.db, ClaimGasRow::key(), row);
      }
      // Stores a module as code the chain runs: its hash
      Checksum256 stored(const Module& module)
      {
         const auto row = codeRowOfModule(module, 0, 0);
         block->db.kvPut(row.db, row.key(), row);
         return row.codeHash;
      }
   };

   // A claim: the hash of its code, and its proof
   using AClaim = std::pair<Checksum256, std::vector<char>>;
   const std::vector<char> aProof{'a', ' ', 'p', 'r', 'o', 'o', 'f'};
   // The 8 bytes of a number, as the burner reads it
   std::vector<char> bytesOf(std::uint64_t n)
   {
      std::vector<char> bytes;
      for (int i = 0; i < 8; ++i)
         bytes.push_back(static_cast<char>(n >> (8 * i)));
      return bytes;
   }
   // The claim of the burner's code whose run counts `counted`
   AClaim burns(const Checksum256& code, std::uint64_t counted)
   {
      REQUIRE(counted >= burnerFixed);
      return {code, bytesOf(counted - burnerFixed)};
   }

   // The transaction of these claims, which names the block of `slot` and
   // states `budget`
   SignedTransaction claimsTrx(std::uint8_t               slot,
                               std::uint16_t              budget,
                               const std::vector<AClaim>& claims)
   {
      Transaction body;
      body.tapos.refBlockIndex = slot;
      body.tapos.claimBudget   = budget;
      for (const auto& claim : claims)
         body.claims.push_back({.verifier = claim.first, .rawData = {'a', ' ', 'k', 'e', 'y'}});
      SignedTransaction trx{psio::shared_pssz<Transaction>{body}, {}};
      for (const auto& claim : claims)
         trx.proofs.push_back(claim.second);
      return trx;
   }

   Said saidOf(const TransactionTrace& trace)
   {
      if (!trace.error)
         return taken;
      return {*trace.error, trace.cause ? static_cast<int>(*trace.cause) : -1};
   }
   // What a check cost this thread: the runs of claims' code it made and
   // the units they used
   template <typename F>
   BlockContext::ClaimWork workOf(F&& check)
   {
      const auto before = BlockContext::claimWork();
      check();
      const auto after = BlockContext::claimWork();
      return {.runs = after.runs - before.runs, .units = after.units - before.units};
   }

   // What the one check says of a transaction: the refusal that left it
   // (or none), what its trace says, how many actions of claims the trace
   // has (one for each claim that was run), what it answered, and what it
   // cost.
   struct Checked
   {
      Said                        thrown;
      Said                        traced;
      std::size_t                 actions = 0;
      BlockContext::ProofsChecked answer;
      BlockContext::ClaimWork     work;
   };
   Checked checkOf(AChain&                           chain,
                   const SignedTransaction&          trx,
                   const std::vector<Checksum256>&   tokens = {},
                   std::optional<RunClock::duration> limit  = std::nullopt)
   {
      Checked          result;
      TransactionTrace trace;
      result.work = workOf(
          [&]
          {
             try
             {
                result.answer =
                    chain.block->verifyProofs(trx, trace, limit, nullptr, [&] { return tokens; });
             }
             catch (const Failure& failure)
             {
                result.thrown = {failure.what(), static_cast<int>(failure.cause)};
             }
             catch (const std::exception& e)
             {
                result.thrown = {e.what(), causeNode};
             }
          });
      result.traced  = saidOf(trace);
      result.actions = trace.actionTraces.size();
      return result;
   }

   // What this node's own pre-check of a pushed transaction leaves: what
   // its trace says, the bytes of its tokens, the runs it says it made,
   // and what it cost.
   struct PreChecked
   {
      Said                       traced;
      std::vector<unsigned char> tokens;
      std::uint64_t              runs = 0;
      BlockContext::ClaimWork    work;
   };
   PreChecked preCheckOf(AChain& chain, const SignedTransaction& trx)
   {
      PreChecked       result;
      TransactionTrace trace;
      const auto       packed = psio::to_pssz(trx);
      result.work             = workOf(
          [&]
          {
             const auto left = chain.block->checkPushed(packed, std::nullopt, true, trace);
             result.tokens   = left.tokens;
             result.runs     = left.runs;
          });
      result.traced = saidOf(trace);
      return result;
   }

   // What the check of a transaction's claims answered, how many runs it
   // kept, how many actions of claims it left, and what it cost: the runs
   // made and the units they used
   struct Work
   {
      Said          thrown;
      std::size_t   kept    = 0;
      std::size_t   actions = 0;
      std::uint64_t runs    = 0;
      std::uint64_t units   = 0;

      friend bool          operator==(const Work&, const Work&) = default;
      friend std::ostream& operator<<(std::ostream& os, const Work& work)
      {
         return os << work.thrown << "; kept " << work.kept << ", actions " << work.actions
                   << ", runs " << work.runs << ", units " << work.units;
      }
   };
   // What a pre-check ended with, the runs of claims' code it made, the
   // units they drew, and how many bytes of tokens it left
   struct Pre
   {
      Said          traced;
      std::uint64_t runs   = 0;
      std::uint64_t units  = 0;
      std::size_t   tokens = 0;

      friend bool          operator==(const Pre&, const Pre&) = default;
      friend std::ostream& operator<<(std::ostream& os, const Pre& pre)
      {
         return os << pre.traced << "; runs " << pre.runs << ", units " << pre.units
                   << ", bytes of tokens " << pre.tokens;
      }
   };

   // What the budget leaves the runs of `claims` claims after their
   // setups, under the default pair
   std::uint64_t leftBy(std::uint16_t budget, std::uint64_t claims)
   {
      return claim_gas::gas(claim_gas::defaultLimit, budget) - claims * claim_gas::defaultSetup;
   }
   // The smallest budget that covers runs that need so much each beyond
   // their setups, under the default pair
   std::uint16_t budgetFor(const std::vector<std::uint64_t>& needs)
   {
      const auto pattern = claim_gas::budget(claim_gas::defaultPair, needs);
      REQUIRE(pattern.has_value());
      return *pattern;
   }

   // doc/consensus/vectors/claim-gas.json
   using Json = rapidjson::Value;
   rapidjson::Document vectors()
   {
      std::ifstream in{PSIBASE_CLAIM_GAS_VECTORS, std::ios::binary};
      REQUIRE(in.good());
      const std::string   text{std::istreambuf_iterator<char>{in}, {}};
      rapidjson::Document file;
      file.Parse(text.data(), text.size());
      REQUIRE(!file.HasParseError());
      REQUIRE(file.IsObject());
      REQUIRE(file.HasMember("budget"));
      return file;
   }
   std::string text(const Json& v)
   {
      REQUIRE(v.IsString());
      return {v.GetString(), v.GetStringLength()};
   }
   // A 64-bit integer, which the file writes as decimal text
   std::uint64_t n64(const Json& v)
   {
      const auto    s     = text(v);
      std::uint64_t value = 0;
      const auto    end   = std::from_chars(s.data(), s.data() + s.size(), value);
      REQUIRE(end.ec == std::errc{});
      REQUIRE(end.ptr == s.data() + s.size());
      return value;
   }
   // What each run a check kept used under `pair`
   std::vector<std::uint64_t> usedBy(const BlockContext::ProofsChecked& checked,
                                     const claim_gas::Pair&             pair)
   {
      std::vector<std::uint64_t> used;
      for (const auto& run : checked.runs)
      {
         const auto of = run.used(pair);
         REQUIRE(of <= ~std::uint64_t{0});
         used.push_back(static_cast<std::uint64_t>(of));
      }
      return used;
   }

   // A CHAIN THAT RUNS ITS TRANSACTIONS (rows 8 to 10): the Rust tests'
   // `Chain::running`, with what of it these rows use.

   // The conformance service (rust/node/conformance): its account
   constexpr AccountNumber conf{"conformcap"};
   // Its committed module, run as it is
   std::vector<char> conformanceModule()
   {
      std::ifstream in{PSIBASE_CONFORMANCE_WASM, std::ios::binary};
      REQUIRE(in.good());
      return {std::istreambuf_iterator<char>{in}, {}};
   }

   // (i64.const VALUE), of any 64 bits
   Code i64of(std::uint64_t bits)
   {
      Code code{0x42};
      auto value = static_cast<std::int64_t>(bits);
      for (;;)
      {
         const auto byte = static_cast<unsigned char>(value & 0x7f);
         value >>= 7;
         if ((value == 0 && !(byte & 0x40)) || (value == -1 && (byte & 0x40)))
         {
            code.push_back(byte);
            return code;
         }
         code.push_back(static_cast<unsigned char>(byte | 0x80));
      }
   }

   // A `transact` THAT RUNS WHAT A TRANSACTION ASKS FOR (the Rust tests'
   // `runs_transact`, operator for operator). A transaction that holds the
   // marker `RUN!` has after it the size of a script (4 bytes) and the
   // script: the conformance service is called with it, as itself (`run`).
   // So a test's transaction does what a script does, in a transaction a
   // node takes or applies.
   //
   //   (module
   //     (import "env" "call"
   //       (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
   //     (memory (export "memory") 2)
   //     ;; (the transaction is placed at 1024 for processTransaction)
   //     (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
   //     (func (export "called") (param i64 i64 i64 i32 i32))
   //     (func (export "processTransaction") (param $at i32) (param $size i32)
   //       (local $p i32) (local $end i32)
   //       (local.set $end (i32.add (local.get $at) (local.get $size)))
   //       (local.set $p (local.get $at))
   //       (block $found
   //         (loop $scan
   //           (if (i32.gt_u (i32.add (local.get $p) (i32.const 8)) (local.get $end))
   //             (then (return)))
   //           (br_if $found
   //             (i32.eq (i32.load align=1 (local.get $p)) (i32.const 0x214e5552)))
   //           (local.set $p (i32.add (local.get $p) (i32.const 1)))
   //           (br $scan)))
   //       (drop (call $call (i64.const CONF) (i64.const CONF) (i64.const RUN)
   //         (i32.add (local.get $p) (i32.const 8))
   //         (i32.load align=1 (i32.add (local.get $p) (i32.const 4)))
   //         (i64.const 0) (i32.const 130000) (i32.const 8)))))
   Module runsTransact()
   {
      constexpr unsigned char i32 = 0x7f, i64 = 0x7e;
      Module                  module{0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00};
      // types: 0 call's, 1 psibase_alloc's, 2 called's,
      // 3 processTransaction's
      Module types{4, 0x60, 8, i64, i64, i64, i32, i32, i64, i32, i32, 1, i64};
      types.insert(types.end(), {0x60, 1, i32, 1, i32});
      types.insert(types.end(), {0x60, 5, i64, i64, i64, i32, i32, 0});
      types.insert(types.end(), {0x60, 2, i32, i32, 0});
      section(module, 1, types);
      Module imports{1};
      named(imports, "env");
      named(imports, "call");
      imports.insert(imports.end(), {0, 0});
      section(module, 2, imports);
      // The functions after the import: psibase_alloc (1), called (2),
      // processTransaction (3)
      section(module, 3, {3, 1, 2, 3});
      // one memory, of two pages
      section(module, 5, {1, 0, 2});
      Module exports{4};
      named(exports, "memory");
      exports.insert(exports.end(), {2, 0});
      named(exports, "psibase_alloc");
      exports.insert(exports.end(), {0, 1});
      named(exports, "called");
      exports.insert(exports.end(), {0, 2});
      named(exports, "processTransaction");
      exports.insert(exports.end(), {0, 3});
      section(module, 7, exports);
      // ($at and $size are the two words it is entered with; $p and $end
      // the locals after them)
      const Code at{0x20, 0}, size{0x20, 1}, p{0x20, 2}, setP{0x21, 2};
      const Code end{0x20, 3}, setEnd{0x21, 3};
      const Code add{0x6a}, load{0x28, 0x00, 0x00};
      Code       scan = at + size + add + setEnd + at + setP;
      scan            = scan + Code{0x02, 0x40, 0x03, 0x40};
      scan            = scan + p + i32c(8) + add + end + Code{0x4b, 0x04, 0x40, 0x0f, 0x0b};
      scan            = scan + p + load + i32c(0x214e5552) + Code{0x46, 0x0d, 0x01};
      scan            = scan + p + i32c(1) + add + setP;
      scan            = scan + Code{0x0c, 0x00, 0x0b, 0x0b};
      Code run        = i64of(conf.value) + i64of(conf.value) + i64of(MethodNumber{"run"}.value);
      run             = run + p + i32c(8) + add;
      run             = run + p + i32c(4) + add + load;
      run             = run + i64c(0) + i32c(130000) + i32c(8) + Code{0x10, 0, 0x1a};
      Module code{3};
      auto   function = [&](const Module& locals, const Code& body)
      {
         uleb(code, locals.size() + body.size() + 1);
         code.insert(code.end(), locals.begin(), locals.end());
         code.insert(code.end(), body.begin(), body.end());
         code.push_back(0x0b);
      };
      function({0}, i32c(1024));
      function({0}, {});
      function({1, 2, i32}, scan + run);
      section(module, 10, code);
      return module;
   }

   // THE DATA OF A RUN OF THE CONFORMANCE SERVICE that opens the native
   // database to read and write and puts these rows, one after the other,
   // each under its condition (`flags` of kvPut: 0 always, 1 where there
   // is no row, 2 where there is one). The Rust tests' `native_puts`.
   struct APut
   {
      std::vector<char> key;
      std::vector<char> value;
      std::uint32_t     flags = 0;
   };
   std::vector<char> nativePuts(const std::vector<APut>& rows)
   {
      std::vector<char> data{'P', 'S', 'I', 'C', 'O', 'N', 'F', 2};
      auto              word = [&](std::uint32_t n)
      {
         for (int i = 0; i < 4; ++i)
            data.push_back(static_cast<char>(n >> (8 * i)));
      };
      auto bytes = [&](const std::vector<char>& b)
      {
         word(static_cast<std::uint32_t>(b.size()));
         data.insert(data.end(), b.begin(), b.end());
      };
      word(11);
      word(2);
      bytes({});
      word(3);
      for (const auto& row : rows)
      {
         word(16);
         word(2);
         bytes(row.key);
         bytes(row.value);
         word(row.flags);
      }
      return data;
   }

   // The transaction of these claims, which names the block of `slot` and
   // states `budget`, for a chain whose `transact` runs what it holds
   // (runsTransact): its one action holds `script`. The Rust tests'
   // `claims_trx`.
   SignedTransaction runsTrx(std::uint8_t                            slot,
                             std::uint16_t                           budget,
                             const std::vector<AClaim>&              claims,
                             const std::optional<std::vector<char>>& script = std::nullopt)
   {
      std::vector<char> data;
      if (script)
      {
         data = {'R', 'U', 'N', '!'};
         for (int i = 0; i < 4; ++i)
            data.push_back(static_cast<char>(script->size() >> (8 * i)));
         data.insert(data.end(), script->begin(), script->end());
      }
      Transaction body;
      body.tapos.refBlockIndex = slot;
      body.tapos.claimBudget   = budget;
      body.actions.push_back(Action{.sender = conf, .service = conf, .rawData = std::move(data)});
      for (const auto& claim : claims)
         body.claims.push_back({.verifier = claim.first, .rawData = {'a', ' ', 'k', 'e', 'y'}});
      SignedTransaction trx{psio::shared_pssz<Transaction>{body}, {}};
      for (const auto& claim : claims)
         trx.proofs.push_back(claim.second);
      return trx;
   }

   // The key of the claim gas record's row, and the row of a record
   std::vector<char> claimGasKey()
   {
      const auto key = psio::to_key(ClaimGasRow::key());
      return {key.begin(), key.end()};
   }
   ClaimGasRow rowOf(const claim_gas::Record& record)
   {
      return {.limit         = record.current.limit,
              .setup         = record.current.setup,
              .previousLimit = record.previous.limit,
              .previousSetup = record.previous.setup,
              .changeBlock   = record.changeBlock};
   }

   // What a transaction or a block was refused with, the words alone (the
   // Rust rows hold the words); nothing where it was taken
   struct Refused
   {
      std::optional<std::string> words;
      Refused() = default;
      Refused(std::string words) : words{std::move(words)} {}
      friend bool          operator==(const Refused&, const Refused&) = default;
      friend std::ostream& operator<<(std::ostream& os, const Refused& refused)
      {
         if (!refused.words)
            return os << "taken";
         return os << "refused: " << *refused.words;
      }
   };

   // A chain whose first block has a `transact` that runs the script a
   // transaction holds (runsTransact) and the conformance service, which
   // then has the privilege; its blocks are made or applied here one
   // after the other, and none is signed.
   struct RunningChain
   {
      SharedDatabase                 database = temporaryDatabase();
      SharedState                    shared{database, WasmCache{16}};
      std::unique_ptr<SystemContext> system   = shared.getSystemContext();
      WriterPtr                      writer   = database.createWriter();
      ConstRevisionPtr               revision = database.getHead();
      // The last block this chain made or applied
      std::optional<Block> last;

      RunningChain()
      {
         ExecutionContext::registerHostFunctions();
         GenesisActionData genesis;
         genesis.services.push_back(genesisServiceOfModule(
             transactionServiceNum, CodeRow::isPrivileged, 1, runsTransact()));
         // (it calls itself in both run modes, gofractally/psibase#2416)
         const auto runModes = CodeRow::allowSubjectiveMode | CodeRow::allowCallbackMode;
         genesis.services.push_back(genesisServiceOfModule(conf, runModes, 1, conformanceModule()));
         Transaction transaction;
         transaction.actions.push_back(Action{.rawData = psio::to_pssz(genesis)});
         SignedTransaction first;
         first.transaction = psio::shared_pssz<Transaction>{transaction};
         inBlock(
             [&](BlockContext& block)
             {
                TransactionTrace trace;
                block.pushTransaction(std::move(first), trace, std::nullopt, false, true);
                INFO("the first block: " << trace.error.value_or(""));
                REQUIRE(!trace.error);
             });
         // The privilege, as `setcode` gives it on a chain: by rewriting
         // the service's code row (isVerify with it)
         inBlock(
             [&](BlockContext& block)
             {
                auto row = block.db.kvGet<CodeRow>(CodeRow::db, codeKey(conf));
                REQUIRE(row.has_value());
                row->flags = CodeRow::isPrivileged | CodeRow::isVerify | runModes;
                block.db.kvPut(CodeRow::db, row->key(), *row);
             });
      }
      ~RunningChain() { shared.addSystemContext(std::move(system)); }

      // The block is made the chain's last
      void finish(BlockContext& block)
      {
         auto [after, id] = block.writeRevision(FixedProver{{}}, Claim{});
         revision         = after;
         last             = block.current;
      }
      // A block on the chain's last, `f` in it
      template <typename F>
      void inBlock(F&& f)
      {
         BlockContext block{*system, revision, writer, true};
         block.start();
         f(block);
         finish(block);
      }
      // Stores a module as code the chain runs, in a block of its own (by
      // the test's own hand): its hash
      Checksum256 stored(const Module& module)
      {
         const auto row = codeRowOfModule(module, 0, 0);
         inBlock([&](BlockContext& block) { block.db.kvPut(row.db, row.key(), row); });
         return row.codeHash;
      }

      // The number of the chain's last block
      BlockNum headNumber()
      {
         Database   db{database, revision};
         const auto session = db.startRead();
         const auto status  = db.kvGet<StatusRow>(StatusRow::db, statusKey());
         REQUIRE(status.has_value());
         REQUIRE(status->head.has_value());
         return status->head->header.blockNum;
      }
      // The `refBlockIndex` that names it
      std::uint8_t headSlot() { return recentBlockSlots(headNumber()).recent; }
      // The number of the block the next run is in
      BlockNum nextBlock() { return headNumber() + 1; }
      // The row of the claim gas record the chain holds, if it has one
      std::optional<std::vector<char>> pairRow()
      {
         Database   db{database, revision};
         const auto session = db.startRead();
         const auto row     = db.kvGetRaw(DbId::native, claimGasKey());
         if (!row)
            return std::nullopt;
         return std::vector<char>{row->begin(), row->end()};
      }
      // The record the node reads from the chain's state
      claim_gas::Record record()
      {
         Database   db{database, revision};
         const auto session = db.startRead();
         return claimGasRecord(db);
      }

      // THE CHECK OF ALL THE PROOFS OF A TRANSACTION under its budget, as
      // a node makes it before it runs the transaction: by the one
      // function, with no token, on a context of its own at the state the
      // next block starts from. What the check left.
      BlockContext::ProofsChecked checkProofs(const SignedTransaction& trx)
      {
         BlockContext proofs{*system, revision};
         proofs.start();
         TransactionTrace trace;
         return proofs.verifyProofs(trx, trace, std::nullopt, nullptr);
      }
      // The transaction pushed into a block as a producer pushes it,
      // handed `checked`
      static Refused pushInto(BlockContext&                              block,
                              SignedTransaction                          trx,
                              std::optional<BlockContext::ProofsChecked> checked = std::nullopt)
      {
         try
         {
            TransactionTrace trace;
            block.pushTransaction(std::move(trx), trace, std::nullopt, true, true,
                                  std::move(checked));
         }
         catch (const std::exception& e)
         {
            return std::string{e.what()};
         }
         return {};
      }
      // TRANSACTIONS AS A PRODUCER TAKES THEM INTO ONE BLOCK
      // (ForkDb::pushTransaction), one after the other: all the proofs of
      // each under its budget, on the state the block starts from; what
      // that check left is handed to the push of the transaction; then
      // the transaction is run in the block. The block is kept where
      // every one was taken. What the first that was refused was refused
      // with, by the check or by its run. `checks` false: the same
      // without the check of their proofs, each is pushed with nothing
      // handed.
      Refused takeAll(const std::vector<SignedTransaction>& trxs, bool checks = true)
      {
         BlockContext block{*system, revision, writer, true};
         block.start();
         for (const auto& trx : trxs)
         {
            std::optional<BlockContext::ProofsChecked> checked;
            if (checks)
            {
               try
               {
                  checked = checkProofs(trx);
               }
               catch (const std::exception& e)
               {
                  return std::string{e.what()};
               }
            }
            if (auto refused = pushInto(block, trx, std::move(checked)); refused.words)
               return refused;
         }
         finish(block);
         return {};
      }
      // One transaction, in a block of its own
      Refused take(const SignedTransaction& trx, bool checks = true)
      {
         return takeAll({trx}, checks);
      }
      Refused takeUnchecked(const SignedTransaction& trx) { return take(trx, false); }

      // What a test does to the checks of a block's transactions, between
      // the door that answers them and the run that takes them
      using Turned = std::function<void(std::vector<BlockContext::ProofsChecked>&)>;
      // A BLOCK ANOTHER CHAIN MADE, AS A NODE APPLIES IT on the state this
      // chain is at (the two chains were built alike): the block is begun;
      // where the node `checks`, all the proofs of each of its
      // transactions are checked under the transaction's budget on the
      // state before the block, by the door every node of this program
      // asks (validateTransactionSignatures), and what the door answers
      // is handed to the run of the block's transactions (`turned`
      // first, where a test gives it); then its transactions are run.
      // What the block was refused with; where it was taken the chain is
      // at it.
      Refused apply(const Block& made, bool checks, const Turned& turned = {})
      {
         BlockContext block{*system, revision, writer, false};
         try
         {
            block.start(Block{made});
            if (checks)
            {
               auto checked =
                   validateTransactionSignatures(*system, block, block.current, revision);
               if (turned)
                  turned(checked);
               block.execAllInBlock(std::move(checked));
            }
            else
               block.execAllInBlock(std::nullopt);
         }
         catch (const std::exception& e)
         {
            return std::string{e.what()};
         }
         finish(block);
         return {};
      }
   };

   // A running chain that holds the code of the checkers G6 is tested
   // with: the burner, one that grows by two pages, and one that calls a
   // third code (two `nop` and the accept). The Rust tests' `Changing`.
   struct Changing
   {
      RunningChain chain;
      Checksum256  burning = chain.stored(burner());
      Checksum256  growing = chain.stored(burner(2, true));
      Checksum256  callee  = chain.stored(checker(Code{0x01, 0x01} + accepting));
      Checksum256  calling =
          chain.stored(moduleOf({.calls = true, .names = callee}, callsTheHash + accepting));

      // The transaction of these claims, stating a budget that covers
      // `needs` under the default pair, whose action puts the claim gas
      // row of the record changed to `to` in the next block, under the
      // condition `flags` of the put.
      SignedTransaction changes(const claim_gas::Pair&            to,
                                const std::vector<std::uint64_t>& needs,
                                const std::vector<AClaim>&        claims,
                                std::uint32_t                     flags = 0)
      {
         const auto row =
             rowOf(claim_gas::changed(claim_gas::defaultRecord, chain.nextBlock(), to));
         return runsTrx(chain.headSlot(), budgetFor(needs), claims,
                        nativePuts({{claimGasKey(), psio::to_pssz(row), flags}}));
      }
   };
   // The claims of a transaction of these rows, of the codes a chain holds
   using Claims = std::function<std::vector<AClaim>(const Changing&)>;
   // One claim of the burner, whose run counts so much
   Claims burning(std::uint64_t counted)
   {
      return [counted](const Changing& on)
      { return std::vector<AClaim>{burns(on.burning, counted)}; };
   }

   // The node's refusals of a put that changes the claim gas pair (G6)
   const std::string changedByNoClaim =
       "a transaction with no claim does not change the claim gas pair";
   const std::string notAcceptedUnder =
       "this transaction's proofs are not accepted under the claim gas pair it writes: ";
}  // namespace

// THE BURNER COUNTS WHAT IT SAYS, to the unit, whatever its proof asks for:
// under a turn of its loop, a whole turn, many. (The rows of the budget
// below stand on it.) Each run is made by the test's own hand, of the
// action the check of a transaction's proofs makes for the claim, with
// nothing drawn for a page.
TEST_CASE("The checker of the budget tests counts what its proof says")
{
   using claim_gas::Run;
   AChain     chain;
   const auto plain   = chain.stored(burner());
   const auto ending  = chain.stored(burner(0, false));
   const auto growing = chain.stored(burner(2, true));
   // What a counted run of the claim of `code` whose proof says `more`
   // ended with, and what is kept of it
   struct Ran
   {
      std::optional<std::string> said;
      std::optional<Run>         run;
   };
   auto ranOf = [&](const Checksum256& code, std::uint64_t more)
   {
      const auto         trx = claimsTrx(held, 0, {{code, bytesOf(more)}});
      SignedTransaction  none;
      TransactionTrace   trace;
      TransactionContext context{*chain.block, none, trace, DbMode::verify()};
      context.countClaim(ample, ClaimDraws::nothing());
      Ran ran;
      try
      {
         context.execNonTrxAction(0, makeVerifyByHash(trx, Checksum256{}, 0),
                                  trace.actionTraces.emplace_back());
      }
      catch (const std::exception& e)
      {
         ran.said = e.what();
      }
      ran.run = context.claimRun();
      return ran;
   };
   for (const std::uint64_t more :
        {std::uint64_t{0}, std::uint64_t{1}, std::uint64_t{5}, std::uint64_t{32'767},
         std::uint64_t{32'768}, std::uint64_t{32'769}, std::uint64_t{65'536},
         std::uint64_t{1'000'000}, std::uint64_t{123'456'789}})
   {
      INFO("a proof that says " << more);
      {
         const auto ran = ranOf(plain, more);
         CHECK(ran.said == std::nullopt);
         CHECK(ran.run == Run{.counted = burnerFixed + more, .called = 0, .pages = 1});
      }
      {
         const auto ran = ranOf(ending, more);
         CHECK(ran.said == "no");
         REQUIRE(ran.run);
         CHECK(ran.run->counted == burnerAborts + more);
      }
      {
         const auto ran = ranOf(growing, more);
         CHECK(ran.said == std::nullopt);
         CHECK(ran.run == Run{.counted = burnerFixed + aGrow + more, .called = 0, .pages = 3});
      }
   }
}

// THE BUDGET OF A TRANSACTION'S PROOFS, BY THE VECTOR FILE'S CASES (`budget`
// of claim-gas.json, which the Rust node program reads too), through the
// check a node makes of every transaction (4.3): on a chain whose pair is
// the case's, a transaction that states the case's budget and has a claim
// for each run of the case, whose code uses exactly what the case says the
// run used (its count and the page of its instance). What the check
// answers is the file's outcome, with the file's text; accepted, it says
// what the sender is billed and what each run used.
//
// A run of code uses at least its page and what it takes to accept: the
// three cases with a run of nothing or of one unit are of the library's
// arithmetic and cannot be made with code. They are counted here.
//
// THE THREE CLAIMS OF ONE CASE NAME THE SAME CODE, and each run is charged
// the page of its own instance: a node that carried what an instance paid
// from one claim's run to the next would answer other numbers for the
// second and the third.
TEST_CASE("A transaction's proofs are held to its budget as the vectors say")
{
   const auto        file          = vectors();
   const std::string refusedPrefix = "refused: ";
   struct Under
   {
      claim_gas::Pair         pair;
      std::unique_ptr<AChain> chain;
      Checksum256             code;
   };
   std::vector<Under>       chains;
   std::size_t              made = 0;
   std::vector<std::string> notMade;
   std::set<std::string>    outcomes;
   for (const auto& c : file["budget"].GetArray())
   {
      const auto name = text(c["name"]);
      INFO(name);
      const claim_gas::Pair pair{.limit = n64(c["limit"]), .setup = n64(c["setup"])};
      REQUIRE(c["claimBudget"].IsUint());
      REQUIRE(c["claimBudget"].GetUint() <= 0xffff);
      const auto                 pattern = static_cast<std::uint16_t>(c["claimBudget"].GetUint());
      std::vector<std::uint64_t> used;
      for (const auto& run : c["used"].GetArray())
         used.push_back(n64(run));
      const auto outcome = text(c["outcome"]);
      // What a run of the burner uses at least under this pair
      const auto least = burnerFixed + claim_gas::page(pair.setup);
      // (a transaction refused for its budget alone has no run)
      const bool runs = outcome != refusedPrefix + underSetup && outcome != refusedPrefix + noClaim;
      if (runs && std::ranges::any_of(used, [&](std::uint64_t of) { return of < least; }))
      {
         notMade.push_back(name);
         continue;
      }
      auto under = std::ranges::find_if(chains, [&](const Under& of) { return of.pair == pair; });
      if (under == chains.end())
      {
         auto chain = std::make_unique<AChain>();
         chain->holdPair(pair);
         const auto code = chain->stored(burner());
         chains.push_back({pair, std::move(chain), code});
         under = chains.end() - 1;
      }
      std::vector<AClaim> claims;
      for (const auto of : used)
         claims.push_back({under->code, bytesOf(of > least ? of - least : 0)});
      const auto trx     = claimsTrx(held, pattern, claims);
      const auto checked = checkOf(*under->chain, trx);
      if (outcome == "accepted")
      {
         REQUIRE(checked.thrown == taken);
         CHECK(checked.traced == taken);
         CHECK(checked.answer.gas == n64(c["billed"]));
         CHECK(checked.answer.budget == pattern);
         CHECK(checked.answer.id == sha256(trx.transaction.data(), trx.transaction.size()));
         // what each run used
         CHECK(usedBy(checked.answer, pair) == used);
         CHECK(checked.actions == used.size());
      }
      else
      {
         REQUIRE(outcome.starts_with(refusedPrefix));
         CHECK(checked.thrown == Said{outcome.substr(refusedPrefix.size()), causeGas});
         CHECK(checked.traced == checked.thrown);
      }
      outcomes.insert(outcome);
      ++made;
   }
   CHECK(notMade == std::vector<std::string>{
                        "two claims, exactly two setups, runs of nothing",
                        "exactly the setups of two claims, runs of nothing",
                        "exactly the setups of two claims, a run of one unit",
                    });
   CHECK(made == 12);
   // (accepted and each of the four refusals)
   CHECK(outcomes.size() == 5);
}

// THE CHECKS OF 4.3 IN THEIR ORDER, AND WHAT A RUN IS HELD TO, on a chain
// under the default pair (a limit of 2^32, a setup of 1,000,000, so a
// page of 250,000): B0, the block the transaction names is held; B0a, as
// many proofs as claims; B1, no claim states the budget 0; B2, the budget
// covers a setup for each claim; B3, each claim's run, held to what the
// budget leaves after the setups, to the unit, by its count AND the pages
// of its instance; B4, the runs together. A run that ends with nothing
// left is over whatever else it did.
TEST_CASE("The checks of a transaction's budget are made in their order")
{
   using claim_gas::Run;
   const auto& pair = claim_gas::defaultPair;
   AChain      chain;
   const auto  id      = chain.stored(burner());
   const auto  aborts  = chain.stored(burner(0, false));
   const auto  growing = chain.stored(burner(2, true));
   const auto  refuses = chain.stored(checker(refusing));
   auto checkAt = [&](std::uint8_t slot, std::uint16_t budget, const std::vector<AClaim>& claims)
   { return checkOf(chain, claimsTrx(slot, budget, claims)); };
   auto check = [&](std::uint16_t budget, const std::vector<AClaim>& claims)
   { return checkAt(held, budget, claims); };
   auto refused = [&](std::uint16_t budget, const std::vector<AClaim>& claims)
   { return check(budget, claims).thrown; };
   // The budget of one claim that needs 300,000 beyond its setup, and of
   // two
   const auto one = budgetFor({300'000});
   const auto two = budgetFor({300'000, 300'000});
   REQUIRE(leftBy(one, 1) == 302'607);
   REQUIRE(leftBy(two, 2) == 601'118);
   const std::uint64_t least = burnerFixed + page;
   const Checksum256   none{};

   // B0 before all: a slot of the record that holds no block
   {
      auto trx = claimsTrx(unheld, one, {burns(id, 800)});
      CHECK(checkOf(chain, trx).thrown == Said{blockNotHeld, causeNode});
      trx.proofs.clear();
      CHECK(checkOf(chain, trx).thrown == Said{blockNotHeld, causeNode});
      // (a proof and no claim: the same)
      auto stray = claimsTrx(unheld, 0, {});
      stray.proofs.push_back(aProof);
      CHECK(checkOf(chain, stray).thrown == Said{blockNotHeld, causeNode});
   }
   // A TRANSACTION WITH NO CLAIM AND NO PROOF IS NOT ASKED WHICH BLOCK IT
   // NAMES. It states the budget 0 all the same (B1).
   {
      const auto checked = checkAt(unheld, 0, {});
      CHECK(checked.thrown == taken);
      CHECK(checked.answer.gas == 0);
      CHECK(checked.answer.budget == 0);
      CHECK(checked.answer.runs.empty());
      CHECK(checkAt(unheld, 1, {}).thrown == Said{noClaim, causeGas});
   }
   // B0a before the budget: a claim with no proof, and a proof with no
   // claim, under a budget that is refused too
   {
      auto noProof = claimsTrx(held, 0, {burns(id, 800)});
      noProof.proofs.clear();
      CHECK(checkOf(chain, noProof).thrown == Said{sizes, causeNode});
      auto stray = claimsTrx(held, one, {});
      stray.proofs.push_back(aProof);
      CHECK(checkOf(chain, stray).thrown == Said{sizes, causeNode});
   }
   // B1: no claim. The budget 0 is accepted, with nothing run and nothing
   // billed; any other is refused.
   {
      const auto checked = check(0, {});
      CHECK(checked.thrown == taken);
      CHECK(checked.answer.gas == 0);
      CHECK(checked.answer.runs.empty());
      CHECK(checked.work == BlockContext::ClaimWork{});
      CHECK(refused(1, {}) == Said{noClaim, causeGas});
      CHECK(refused(0xffff, {}) == Said{noClaim, causeGas});
   }
   // B2: under a setup for each claim, before any claim is looked at (a
   // claim that names no code is not refused as that)
   {
      const auto fits = claim_gas::smallest(pair.limit, pair.setup);
      REQUIRE(fits.has_value());
      const auto under = static_cast<std::uint16_t>(*fits - 1);
      CHECK(refused(0, {burns(id, 800)}) == Said{underSetup, causeGas});
      CHECK(refused(under, {burns(id, 800)}) == Said{underSetup, causeGas});
      CHECK(refused(under, {{none, {}}}) == Said{underSetup, causeGas});
      CHECK(refused(one, {burns(id, 800), burns(id, 800)}) == Said{underSetup, causeGas});
      CHECK(check(one, {burns(id, 800), burns(id, 800)}).work == BlockContext::ClaimWork{});
      CHECK(refused(*fits, {{none, {}}}).words == namesNoCode);
   }

   // B3: ONE RUN, TO THE UNIT. What the budget leaves is 302,607: a run
   // that uses exactly that (its count and its one page) is accepted, and
   // one unit more is over.
   {
      const auto most    = leftBy(one, 1);
      const auto checked = check(one, {burns(id, most - page)});
      REQUIRE(checked.thrown == taken);
      CHECK(checked.answer.gas == claim_gas::gas(pair.limit, one));
      CHECK(checked.answer.runs ==
            std::vector{Run{.counted = most - page, .called = 0, .pages = 1}});
      // (the run was given what the budget leaves and one more, and used
      // what the budget leaves)
      CHECK(checked.work == BlockContext::ClaimWork{.runs = 1, .units = most});
      const auto more = check(one, {burns(id, most - page + 1)});
      CHECK(more.thrown == Said{over, causeGas});
      CHECK(more.traced == Said{over, causeGas});
      CHECK(more.actions == 1);
      CHECK(more.work == BlockContext::ClaimWork{.runs = 1, .units = most + 1});
      const auto small = check(one, {burns(id, burnerFixed)});
      REQUIRE(small.thrown == taken);
      CHECK(usedBy(small.answer, pair) == std::vector{least});
   }
   // THE PAGES ARE IN IT. This code grows by two pages: it holds three. A
   // run whose count the budget covers but not its pages is over, and one
   // that fits with its pages to the unit is accepted.
   {
      const auto wide = budgetFor({800'000});
      const auto most = leftBy(wide, 1);
      REQUIRE(most == 802'350);
      auto grown = [&](std::uint64_t counted) -> AClaim
      { return {growing, bytesOf(counted - burnerFixed - aGrow)}; };
      const auto checked = check(wide, {grown(most - 3 * page)});
      REQUIRE(checked.thrown == taken);
      CHECK(checked.answer.runs ==
            std::vector{Run{.counted = most - 3 * page, .called = 0, .pages = 3}});
      CHECK(refused(wide, {grown(most - 3 * page + 1)}) == Said{over, causeGas});
      // (the same count fits the budget by far where the code does not
      // grow)
      CHECK(refused(wide, {burns(id, most - 3 * page + 1)}) == taken);
      // (under the budget of one page its count alone would fit: over)
      CHECK(refused(one, {grown(800)}) == Said{over, causeGas});
   }
   // NOTHING LEFT IS OVER, WHATEVER ELSE THE RUN DID. This code aborts
   // when it has used what its proof says: within the budget the claim is
   // refused by its abort; where the run has used the budget and one
   // unit, by the node.
   {
      const auto most = leftBy(one, 1);
      auto       ends = [&](std::uint64_t counted) -> AClaim
      { return {aborts, bytesOf(counted - burnerAborts)}; };
      const auto within = check(one, {ends(most - page)});
      CHECK(within.thrown.words == "no");
      CHECK(within.traced == Said{"no", causeService});
      const auto beyond = check(one, {ends(most - page + 1)});
      CHECK(beyond.thrown == Said{over, causeGas});
      CHECK(beyond.traced == Said{over, causeGas});
   }
   // CODE THAT NEVER ENDS is over, wherever it loops (4.4)
   {
      const std::pair<const char*, Checksum256> endless[] = {
          {"the start section's function", chain.stored(moduleOf({.begin = forEver}, accepting))},
          {"the export start", chain.stored(moduleOf({.start = forEver}, accepting))},
          {"called", chain.stored(checker(forEver))},
      };
      for (const auto& [place, code] : endless)
      {
         INFO(place);
         const auto checked = check(one, {{code, aProof}});
         CHECK(checked.thrown == Said{over, causeGas});
         CHECK(checked.work == BlockContext::ClaimWork{.runs = 1, .units = leftBy(one, 1) + 1});
      }
   }

   // B4: THE RUNS TOGETHER. Two claims under a budget that leaves 601,118:
   // each run may use that, and the two together no more.
   {
      const auto most    = leftBy(two, 2);
      const auto half    = most / 2;
      const auto checked = check(two, {burns(id, half - page), burns(id, most - half - page)});
      REQUIRE(checked.thrown == taken);
      CHECK(usedBy(checked.answer, pair) == std::vector{half, most - half});
      CHECK(refused(two, {burns(id, half - page), burns(id, most - half - page + 1)}) ==
            Said{together, causeGas});
      // (in either order of the claims)
      CHECK(refused(two, {burns(id, most - half - page + 1), burns(id, half - page)}) ==
            Said{together, causeGas});
      // One run alone may use all of it where the other could: here the
      // other uses its least, and the first all that is left; a unit
      // more, and the two together are over.
      CHECK(refused(two, {burns(id, most - least - page), burns(id, burnerFixed)}) == taken);
      CHECK(refused(two, {burns(id, most - least - page + 1), burns(id, burnerFixed)}) ==
            Said{together, causeGas});
      // A RUN THAT IS OVER BY ITSELF is refused as that, also where the
      // runs together are over too: where it had the whole of what the
      // budget leaves, which is the first claim's run.
      CHECK(refused(two, {burns(id, most - page + 1), burns(id, burnerFixed)}) ==
            Said{over, causeGas});
      // After a run that used some of it the same run is given what is
      // left and no more: the node does not run it on to learn whether it
      // is over by itself too, and says what it knows, that the runs
      // together are over. (The verdict is the rule; which of the two
      // texts a node gives is not: 4.3.)
      CHECK(refused(two, {burns(id, burnerFixed), burns(id, most - page + 1)}) ==
            Said{together, causeGas});
   }
   // A CLAIM ITS CODE REFUSES is refused as that, within its budget; the
   // claims after it are not run (one action in the trace: the first
   // claim's)
   {
      const auto checked = check(two, {{refuses, aProof}, burns(id, 800)});
      CHECK(checked.thrown.words == notAccepted);
      CHECK(checked.actions == 1);
      CHECK(checked.work.runs == 1);
      // (accepted: an action for each claim that was run)
      const auto both = check(two, {burns(id, 800), burns(id, 900)});
      REQUIRE(both.thrown == taken);
      CHECK(both.actions == 2);
      CHECK(both.answer.runs.size() == 2);
   }
}

// THE WORK A NODE DOES FOR THE PROOFS OF ONE TRANSACTION IS WITHIN THE
// BUDGET THE TRANSACTION STATES (4.3, "What a check costs a node"). A run
// is given what the runs before it left of `R` and one unit more, and the
// first run that cannot end in that ends the check. So a transaction of
// many claims, each within `R` by itself and together far over it, costs
// a node `R` and one unit whatever the number of its claims, and not that
// number of times `R`. Counted, not timed: the runs the node made (an
// action in the trace for each) and the units they used
// (BlockContext::claimWork).
//
// The verdict is that of running every claim and adding up afterwards:
// accepted exactly where the runs together are within `R`.
TEST_CASE("The work for a transaction's proofs is within the budget it states")
{
   constexpr std::size_t claimCount = 8;
   AChain                chain;
   const auto            id      = chain.stored(burner());
   const auto            aborts  = chain.stored(burner(0, false));
   const auto            endless = chain.stored(checker(forEver));
   // Eight claims, under a budget that leaves their runs `r`
   const auto budget = budgetFor(std::vector<std::uint64_t>(claimCount, 1'000'000));
   const auto r      = leftBy(budget, claimCount);
   REQUIRE(r == 8'004'048);
   auto work = [&](const std::vector<AClaim>& claims)
   {
      REQUIRE(claims.size() == claimCount);
      const auto checked = checkOf(chain, claimsTrx(held, budget, claims));
      INFO("the check said: " << checked.thrown);
      CHECK(checked.traced == checked.thrown);
      return Work{checked.thrown, checked.answer.runs.size(), checked.actions, checked.work.runs,
                  checked.work.units};
   };
   // A run of the burner that uses `used` in all, its page with it
   auto uses   = [&](std::uint64_t used) { return burns(id, used - page); };
   auto filled = [&](std::vector<AClaim> first, const AClaim& rest)
   {
      first.resize(claimCount, rest);
      return first;
   };
   const Said    runOver{over, causeGas};
   const Said    runsOver{together, causeGas};
   constexpr int all = claimCount;

   // EACH WITHIN `r`, TOGETHER OVER: every run uses three eighths of `r`.
   // The third cannot end in what the first two left, and ends the check:
   // three runs and `r + 1` units, not eight runs and three times `r`.
   const auto each = r / 8 * 3;
   CHECK(work(filled({}, uses(each))) == Work{runsOver, 0, 3, 3, r + 1});
   // Code that never ends is given what is left too, and not `r` again
   CHECK(work(filled({uses(each), uses(each), {endless, aProof}}, uses(each))) ==
         Work{runsOver, 0, 3, 3, r + 1});
   // (as the first claim it has the whole of `r`, and is over by itself)
   CHECK(work(filled({{endless, aProof}}, uses(each))) == Work{runOver, 0, 1, 1, r + 1});
   // THE LAST UNIT: eight runs that use `r` between them are accepted,
   // and with one unit more in the last the runs together are over
   const auto eighth = r / 8;
   REQUIRE(eighth * 8 == r);
   CHECK(work(filled({}, uses(eighth))) == Work{taken, all, all, all, r});
   {
      auto oneMore            = filled({}, uses(eighth));
      oneMore[claimCount - 1] = uses(eighth + 1);
      CHECK(work(oneMore) == Work{runsOver, 0, all, all, r + 1});
   }
   // A CLAIM ITS CODE REFUSES within what is left is refused as that, and
   // the claims after it are not run. Code that would refuse after more
   // than is left does not get that far.
   auto ends = [&](std::uint64_t used) -> AClaim
   { return {aborts, bytesOf(used - page - burnerAborts)}; };
   {
      const auto checked =
          checkOf(chain, claimsTrx(held, budget, filled({uses(each), ends(each)}, uses(each))));
      CHECK(checked.thrown.words == "no");
      CHECK(checked.traced == Said{"no", causeService});
      CHECK(checked.actions == 2);
      CHECK(checked.work == BlockContext::ClaimWork{.runs = 2, .units = 2 * each});
   }
   CHECK(work(filled({uses(each), uses(each), ends(each)}, uses(each))) ==
         Work{runsOver, 0, 3, 3, r + 1});
}

// A PUSHED TRANSACTION'S PRE-CHECK IS HELD TO THE BUDGET IT STATES (4.3,
// "What a check costs a node"; 4.5). A node that is pushed a transaction
// checks its proofs before it queues it: nobody has paid for that work
// yet, so it is held to what the transaction itself states, by the rule
// of a block's door and in its words:
//
// * a transaction with more claims than its budget pays setups for is
//   refused before the code of any claim is run, whatever it states: the
//   whole limit pays 4,294 setups under the default pair, and no more;
// * the claims are run in their order, and after one that fails no later
//   claim is run;
// * a run is given what the runs before it left and one unit more, so
//   the runs together draw the budget and one unit at the most, however
//   many claims there are.
//
// A check that accepted leaves the token of each claim's run, 32 bytes a
// claim. NOT YET: a block's door that is handed them takes those runs and
// makes none. This program remembers no run, so that door runs every
// claim, and leaves what a door with no token leaves.
//
// Counted, not timed: the runs made and the units they drew
// (BlockContext::claimWork, which is this thread's). The check is asked
// as the row of a transaction's check asks it (BlockContext::checkPushed).
TEST_CASE("A pushed transaction's pre-check is held to the budget it states")
{
   constexpr std::size_t claimCount = 8;
   AChain                chain;
   const auto            id      = chain.stored(burner());
   const auto            aborts  = chain.stored(burner(0, false));
   const auto            endless = chain.stored(checker(forEver));
   // Eight claims, under a budget that leaves their runs `r`
   const auto budget = budgetFor(std::vector<std::uint64_t>(claimCount, 1'000'000));
   const auto stated = claim_gas::gas(claim_gas::defaultLimit, budget);
   const auto r      = leftBy(budget, claimCount);
   REQUIRE(stated == 16'004'048);
   REQUIRE(r == 8'004'048);
   auto pre = [&](const SignedTransaction& trx)
   {
      const auto left = preCheckOf(chain, trx);
      INFO("the pre-check said: " << left.traced);
      // (the runs it says it made are the runs that were made)
      CHECK(left.runs == left.work.runs);
      return Pre{left.traced, left.work.runs, left.work.units, left.tokens.size()};
   };
   // A run of the burner that uses `used` in all, its page with it
   auto uses   = [&](std::uint64_t used) { return burns(id, used - page); };
   auto filled = [&](std::vector<AClaim> first, const AClaim& rest, std::size_t claims)
   {
      first.resize(claims, rest);
      return claimsTrx(held, budget, first);
   };
   const Said runOver{over, causeGas};
   const Said runsOver{together, causeGas};
   const Said under{underSetup, causeGas};
   const auto each = r / 8 * 3;

   // MORE CLAIMS THAN THE BUDGET PAYS SETUPS FOR: refused before the code
   // of any claim is run. The budget states 16,004,048, which pays the
   // setups of sixteen claims and not of seventeen.
   CHECK(pre(filled({}, uses(each), 17)) == Pre{under, 0, 0, 0});
   // (sixteen are paid for, with 4,048 left for their runs: the first is
   // run and cannot end in that)
   CHECK(pre(filled({}, uses(each), 16)) == Pre{runOver, 1, 4'048 + 1, 0});
   // WHATEVER A TRANSACTION STATES: the whole limit, 4,294,967,296, pays
   // 4,294 setups of 1,000,000. With 4,295 claims nothing is run.
   REQUIRE(claim_gas::gas(claim_gas::defaultLimit, 0xffff) == claim_gas::defaultLimit);
   REQUIRE(claim_gas::defaultLimit / claim_gas::defaultSetup == 4'294);
   CHECK(pre(claimsTrx(held, 0xffff, std::vector<AClaim>(4'295, uses(each)))) ==
         Pre{under, 0, 0, 0});

   // AFTER A CLAIM THAT FAILS NO LATER CLAIM IS RUN: the second of eight
   // refuses its proof. Two runs, and what the two drew.
   auto ends = [&](std::uint64_t used) -> AClaim
   { return {aborts, bytesOf(used - page - burnerAborts)}; };
   CHECK(pre(filled({uses(each), ends(each)}, uses(each), claimCount)) ==
         Pre{Said{"no", causeService}, 2, 2 * each, 0});

   // THE RUNS TOGETHER DRAW THE BUDGET AND ONE UNIT AT THE MOST. Eight
   // claims that each use three eighths of `r`: each fits by itself, and
   // the third cannot end in what the first two left. Three runs and
   // `r + 1` units, not eight runs and three times `r`.
   CHECK(pre(filled({}, uses(each), claimCount)) == Pre{runsOver, 3, r + 1, 0});
   // Code that never ends is given what is left, and not the chain's
   // limit: as the third claim, and as the first
   CHECK(pre(filled({uses(each), uses(each), {endless, aProof}}, uses(each), claimCount)) ==
         Pre{runsOver, 3, r + 1, 0});
   CHECK(pre(filled({{endless, aProof}}, uses(each), claimCount)) == Pre{runOver, 1, r + 1, 0});

   // WITHIN THE BUDGET, TO THE LAST UNIT: eight runs that use `r` between
   // them are accepted, and the check leaves the token of each run, 32
   // bytes a claim. With one unit more in the last the runs together are
   // over.
   const auto eighth = r / 8;
   REQUIRE(eighth * 8 == r);
   const auto within = filled({}, uses(eighth), claimCount);
   const auto left   = preCheckOf(chain, within);
   CHECK(left.traced == taken);
   CHECK(left.runs == claimCount);
   CHECK(left.work == BlockContext::ClaimWork{.runs = claimCount, .units = r});
   REQUIRE(left.tokens.size() == claimCount * 32);
   {
      std::vector<AClaim> oneMore(claimCount, uses(eighth));
      oneMore[claimCount - 1] = uses(eighth + 1);
      CHECK(pre(claimsTrx(held, budget, oneMore)) == Pre{runsOver, claimCount, r + 1, 0});
   }

   // A BLOCK'S DOOR THAT IS HANDED THOSE TOKENS. NOT YET a door that takes
   // the eight runs and makes none: this program remembers no run, and a
   // claim taken by a token must be held to the budget by what its run
   // used. So the door runs the eight, with the tokens as with none, and
   // leaves the same.
   std::vector<Checksum256> tokens(claimCount);
   for (std::size_t i = 0; i < claimCount; ++i)
      std::copy_n(left.tokens.begin() + 32 * i, 32, tokens[i].begin());
   const auto handed = checkOf(chain, within, tokens);
   REQUIRE(handed.thrown == taken);
   CHECK(handed.answer.runs.size() == claimCount);
   CHECK(handed.actions == claimCount);
   CHECK(handed.work == BlockContext::ClaimWork{.runs = claimCount, .units = r});
   const auto bare = checkOf(chain, within);
   REQUIRE(bare.thrown == taken);
   CHECK(bare.answer.runs == handed.answer.runs);
   CHECK(bare.answer.gas == handed.answer.gas);
   CHECK(bare.actions == claimCount);
   CHECK(bare.work == handed.work);
}

// THE PAIR A TRANSACTION IS HELD TO IS THE ONE IN FORCE AT THE BLOCK IT
// NAMES (4.2, 4.3), in what its runs may use too. A chain changed its
// pair; a transaction that names a block before the change is held to the
// pair before, and the same transaction naming a block from the change on
// to the new one. Each way round: a budget and a run the old pair takes
// and the new one does not, and a budget the new pair takes and the old
// one does not. (The pair is written into the state by the test's own
// hand, with the block it changed in.)
TEST_CASE("A transaction's runs are held to the pair in force at the block it names")
{
   AChain                  chain;
   const auto              id = chain.stored(burner());
   const claim_gas::Pair   to{.limit = 1'000'000'000, .setup = 50'000};
   constexpr std::uint8_t  after     = 7;
   constexpr std::uint32_t changedAt = 200;
   chain.holdBlock(after, changedAt);
   chain.holdPair(to, changedAt);
   auto check = [&](std::uint8_t slot, std::uint16_t budget, std::uint64_t counted)
   { return checkOf(chain, claimsTrx(slot, budget, {burns(id, counted)})); };
   // The budget 420 states 1,720,425 under the old pair, which leaves
   // 720,425 after the setup, and 400,567 under the new, which leaves
   // 350,567. A count of 400,000 is 650,000 with the old pair's page and
   // 412,500 with the new one's.
   REQUIRE(claim_gas::gas(claim_gas::defaultLimit, 420) == 1'720'425);
   REQUIRE(claim_gas::gas(to.limit, 420) == 400'567);
   {
      const auto before = check(held, 420, 400'000);
      REQUIRE(before.thrown == taken);
      CHECK(before.answer.gas == 1'720'425);
      CHECK(usedBy(before.answer, claim_gas::defaultPair) == std::vector<std::uint64_t>{650'000});
      CHECK(check(after, 420, 400'000).thrown == Said{over, causeGas});
   }
   // The budget 105 states 430,106 under the old pair, which is under its
   // setup, and 100,141 under the new, which covers its setup and a run
   // of 1,000 with its page (13,500).
   {
      CHECK(check(held, 105, 1'000).thrown == Said{underSetup, causeGas});
      const auto later = check(after, 105, 1'000);
      REQUIRE(later.thrown == taken);
      CHECK(later.answer.gas == 100'141);
      CHECK(usedBy(later.answer, to) == std::vector<std::uint64_t>{13'500});
   }
}

// A NODE'S OWN TIME LIMIT IS TOLD APART (4.4): a run the node's clock cuts
// off declines the transaction as timed out, with the cause of a timeout,
// and says nothing of the budget, though the run was counted and ended
// short of what it was given. Code that never ends, under the largest
// budget a transaction can state (2^32 units less the setup) and a limit
// of 20 ms: the clock ends it long before the gas does. The same code
// under a small budget and no limit is over (above).
//
// THE TIMING: the rows stand on a run of some thousand million units
// taking longer than 20 ms, which it does by far on any engine; a slow
// machine only brings the clock's end sooner.
TEST_CASE("A claim's run the node's clock cuts off is timed out, not over its budget")
{
   AChain     chain;
   const auto endless = chain.stored(checker(forEver));
   const auto most    = leftBy(0xffff, 1);
   const auto checked = checkOf(chain, claimsTrx(held, 0xffff, {{endless, aProof}}), {},
                                std::chrono::milliseconds(20));
   CHECK(checked.thrown.words == timedOut);
   CHECK(checked.traced == Said{timedOut, causeTimeout});
   CHECK(checked.actions == 1);
   CHECK(checked.work.runs == 1);
   // (it was counted: it used some of what it was given, and not all)
   CHECK(checked.work.units > 0);
   CHECK(checked.work.units <= most);

   // AND WHERE THE RUN HAS NOTHING LEFT WHEN THE CLOCK ENDS IT. This code
   // grows its memory by seven pages and never ends, on a chain whose
   // page costs an eighth of its limit: when the clock ends the run the
   // node finds it grown by more than it can pay for, and it has nothing
   // left. It is timed out all the same, and not over its budget.
   //
   // (UNTIL THE GATE OF GROWS IS BUILT, doc/consensus/cpp-follows.md: a
   // grow the run cannot pay for then ends the run at the grow, as over,
   // and this row goes.)
   AChain                other;
   const claim_gas::Pair dear{.limit = std::uint64_t{1} << 34, .setup = std::uint64_t{1} << 33};
   other.holdPair(dear);
   const auto growsFirst =
       other.stored(moduleOf({.most = 8}, i32c(7) + Code{0x40, 0x00, 0x1a} + forEver));
   REQUIRE(claim_gas::gas(dear.limit, 0xffff) == dear.limit);
   const auto given = dear.limit - dear.setup + 1;
   const auto cut   = checkOf(other, claimsTrx(held, 0xffff, {{growsFirst, aProof}}), {},
                              std::chrono::milliseconds(20));
   CHECK(cut.thrown.words == timedOut);
   CHECK(cut.traced == Said{timedOut, causeTimeout});
   // (all it was given: what it had left when the clock ended it did not
   // pay for the pages, and was taken)
   CHECK(cut.work == BlockContext::ClaimWork{.runs = 1, .units = given});
}

// G6 IN THE NODE (doc/consensus/claims-build.md, 4.2): A TRANSACTION THAT
// CHANGES THE CLAIM GAS PAIR IS HELD TO THE PAIR IT WRITES, by what the
// check of its own proofs left when a producer took it, handed to the
// push of the transaction as an argument
// (BlockContext::pushTransaction). The transaction of each case here is
// taken by a chain under the default pair (a limit of 2^32, a setup of
// 1,000,000, a page of 250,000): its proofs are accepted under that pair
// every time, and its action puts the row of a new pair. The put is
// refused where the same proofs would not be accepted under the pair
// written: the transaction fails, and the row is not written.
//
// A transaction can so fail for a change it asked for and could not have
// made (under a condition that does not hold the put writes nothing): the
// rule is asked of every put of the row whose pair differs from the
// record there, before the condition is looked at, as G4 and G5 are.
TEST_CASE("A change of the claim gas pair is held to the proofs of its transaction")
{
   using claim_gas::Pair;
   const Pair larger{.limit = 2'000'000'000, .setup = 60'000};
   // A new chain for each case (a pair changes once within its reach):
   // what the transaction ended with. The row is written where the
   // transaction was taken, and only there.
   auto ends = [&](const Pair& to, const std::vector<std::uint64_t>& needs, const Claims& claims)
   {
      INFO("the pair written: a limit of " << to.limit << ", a setup of " << to.setup);
      Changing   on;
      const auto row =
          rowOf(claim_gas::changed(claim_gas::defaultRecord, on.chain.nextBlock(), to));
      const auto                       refused = on.chain.take(on.changes(to, needs, claims(on)));
      std::optional<std::vector<char>> written;
      if (!refused.words)
         written = psio::to_pssz(row);
      CHECK((on.chain.pairRow() == written));
      return refused;
   };
   const Claims least = burning(burnerFixed);

   // ACCEPTED: one claim whose run fits the budget under both pairs
   CHECK(ends(larger, {300'000}, least) == Refused{});
   // A SETUP THE BUDGET DOES NOT COVER under the pair written
   CHECK(ends({.limit = claim_gas::defaultLimit, .setup = 2'000'000}, {300'000}, least) ==
         Refused{notAcceptedUnder + underSetup});
   // A LIMIT UNDER THE TRANSACTION'S OWN RUN, TO THE UNIT. The budget
   // (318 of 1,048,512) states 1,272 under a limit of 4 * 1,048,512; the
   // setup written is 0, so a page costs nothing and the run may use
   // 1,272: a run that counted 1,272 is within it, one of 1,273 is over.
   const Pair tight{.limit = 4 * 1'048'512, .setup = 0};
   REQUIRE(budgetFor({300'000}) == 318);
   CHECK(ends(tight, {300'000}, burning(1'272)) == Refused{});
   CHECK(ends(tight, {300'000}, burning(1'273)) == Refused{notAcceptedUnder + over});
   // TWO CLAIMS, EACH RUN WITHIN THE PAIR WRITTEN AND THE TWO TOGETHER
   // OVER. The budget (635) states 1,270 under a limit of 2,097,024; two
   // setups of 4 leave 1,262, a page is 1, and each run used 734.
   const Pair   narrow{.limit = 2 * 1'048'512, .setup = 4};
   const Claims two = [](const Changing& on)
   { return std::vector<AClaim>{burns(on.burning, burnerFixed), burns(on.burning, burnerFixed)}; };
   REQUIRE(budgetFor({300'000, 300'000}) == 635);
   CHECK(ends(narrow, {300'000, 300'000}, two) == Refused{notAcceptedUnder + together});
   // (one of them alone is within it)
   CHECK(ends(narrow, {300'000, 300'000}, least) == Refused{});
   CHECK(ends({.limit = 4 * 1'048'512, .setup = 4}, {300'000, 300'000}, two) == Refused{});

   // A RUN THAT CALLED A CODE is counted with the setup written for the
   // code and the page written for each of its two instances. Its budget
   // (635) leaves 1,601,118 under the default pair, where the run used
   // its count and 1,500,000. Under a setup of 1,040,000 it leaves
   // 1,561,118, and the run used its count and 1,560,000: over by its
   // count. A run that called nothing fits by far.
   const Pair   dearCode{.limit = claim_gas::defaultLimit, .setup = 1'040'000};
   const Claims calls = [](const Changing& on)
   { return std::vector<AClaim>{{on.calling, aProof}}; };
   REQUIRE(budgetFor({1'600'000}) == 635);
   CHECK(ends(dearCode, {1'600'000}, calls) == Refused{notAcceptedUnder + over});
   CHECK(ends(dearCode, {1'600'000}, least) == Refused{});
   // (and it fits a setup under which the code and the pages cost less
   // than the budget leaves: 1,030,000 leaves 1,571,118 for 1,545,000
   // and the count)
   CHECK(ends({.limit = claim_gas::defaultLimit, .setup = 1'030'000}, {1'600'000}, calls) ==
         Refused{});
   // THE PAGES A RUN HELD are counted with the page written. This code
   // grew to three pages. Its budget (440) leaves 802,350 under the
   // default pair, where the pages are 750,000; under a setup of
   // 1,100,000 it leaves 702,350, and three pages are 825,000.
   const Pair   dearPage{.limit = claim_gas::defaultLimit, .setup = 1'100'000};
   const Claims grew = [](const Changing& on)
   { return std::vector<AClaim>{{on.growing, bytesOf(0)}}; };
   REQUIRE(budgetFor({800'000}) == 440);
   CHECK(ends(dearPage, {800'000}, grew) == Refused{notAcceptedUnder + over});
   CHECK(ends(dearPage, {800'000}, least) == Refused{});

   // NO CLAIM: a transaction that shows nothing changes no pair
   CHECK(ends(larger, {}, [](const Changing&) { return std::vector<AClaim>{}; }) ==
         Refused{changedByNoClaim});

   // A TRANSACTION PUSHED WITH NOTHING HANDED OF ITS PROOFS changes no
   // pair, whatever its claims
   {
      Changing   on;
      const auto trx = on.changes(larger, {300'000}, least(on));
      CHECK(on.chain.takeUnchecked(trx) == Refused{changedByNoClaim});
      CHECK_FALSE(on.chain.pairRow().has_value());
      // (the same transaction, its proofs checked: taken)
      CHECK(on.chain.take(trx) == Refused{});
      const auto record = on.chain.record();
      CHECK(record.current.limit == larger.limit);
      CHECK(record.current.setup == larger.setup);
      // THE RECORD THAT IS THERE, PUT AGAIN, changes no pair: the rule is
      // not asked, and a transaction with no claim makes the put
      const auto again = runsTrx(on.chain.headSlot(), 0, {},
                                 nativePuts({{claimGasKey(), psio::to_pssz(rowOf(record)), 0}}));
      CHECK(on.chain.take(again) == Refused{});
      CHECK((on.chain.record() == record));
   }

   // A PUT THAT WRITES NOTHING IS HELD TO THE RULE ALL THE SAME: the rule
   // is asked before the put's condition is looked at.
   // No row is there, and the condition is "where there is one" (2):
   for (const bool claims : {true, false})
   {
      INFO("no row, a put where there is one; with claims: " << claims);
      Changing   on;
      const auto trx =
          claims ? on.changes(larger, {300'000}, least(on), 2) : on.changes(larger, {}, {}, 2);
      CHECK(on.chain.take(trx) == (claims ? Refused{} : Refused{changedByNoClaim}));
      CHECK_FALSE(on.chain.pairRow().has_value());
   }
   // A row is there (the default record, written out: its pair may
   // change), and the condition is "where there is none" (1):
   for (const bool claims : {true, false})
   {
      INFO("a row, a put where there is none; with claims: " << claims);
      Changing   on;
      const auto defaultRow = psio::to_pssz(ClaimGasRow{});
      const auto writes =
          runsTrx(on.chain.headSlot(), 0, {}, nativePuts({{claimGasKey(), defaultRow, 0}}));
      REQUIRE(on.chain.take(writes) == Refused{});
      CHECK((on.chain.pairRow() == std::optional{defaultRow}));
      const auto trx =
          claims ? on.changes(larger, {300'000}, least(on), 1) : on.changes(larger, {}, {}, 1);
      CHECK(on.chain.take(trx) == (claims ? Refused{} : Refused{changedByNoClaim}));
      CHECK((on.chain.pairRow() == std::optional{defaultRow}));
   }
}

// WHAT A PUSH WAS HANDED IS THAT PUSH'S ALONE (this file's own row, no
// Rust row yet). The id of a transaction does not cover its proofs: the
// same transaction can be pushed with one proof and then with another. A
// push that ends before its run (here the transaction carries subjective
// data, which a producer sets itself) ends with what it was handed, and
// the next push of the same transaction is held to the check of THE PROOF
// IT IS PUSHED WITH: a node that applies the block judges by the proof
// the block holds, and so does the node that makes it.
//
// One transaction, two proofs. It changes the pair to a limit under which
// its budget (318) states 1,272 and a page costs nothing; the run of the
// one proof counts 1,272, which is within it, and the run of the other
// 1,273, which is over by a unit.
TEST_CASE("A transaction pushed again is held to the proof it is pushed with")
{
   using claim_gas::Pair;
   const Pair        tight{.limit = 4 * 1'048'512, .setup = 0};
   const std::string setByProducer = "Subjective data should be set by the block producer";
   REQUIRE(budgetFor({300'000}) == 318);
   // The first push carries subjective data and the proof whose run
   // counts `firstCounts`; the second is of the same transaction with the
   // proof whose run counts `thenCounts`: what the second ended with
   auto pushedAgain = [&](std::uint64_t firstCounts, std::uint64_t thenCounts)
   {
      Changing   on;
      auto       first = on.changes(tight, {300'000}, burning(firstCounts)(on));
      const auto then  = on.changes(tight, {300'000}, burning(thenCounts)(on));
      // (one transaction, two proofs)
      REQUIRE(sha256(first.transaction.data(), first.transaction.size()) ==
              sha256(then.transaction.data(), then.transaction.size()));
      REQUIRE(first.proofs != then.proofs);
      first.subjectiveData.emplace();
      BlockContext block{*on.chain.system, on.chain.revision, on.chain.writer, true};
      block.start();
      CHECK(RunningChain::pushInto(block, first, on.chain.checkProofs(first)) ==
            Refused{setByProducer});
      return RunningChain::pushInto(block, then, on.chain.checkProofs(then));
   };
   // The first within, the second over by a unit: refused, by its own
   // proof
   CHECK(pushedAgain(1'272, 1'273) == Refused{notAcceptedUnder + over});
   // The other way round: taken, by its own proof
   CHECK(pushedAgain(1'273, 1'272) == Refused{});
}

// A BLOCK IS APPLIED BY THE SAME CHECK (4.3, 4.6): a node that applies a
// block checks all the proofs of each of its transactions under the
// transaction's budget on the state the block starts from
// (validateTransactionSignatures), and what each check left is handed to
// the run of the block's transactions, for G6.
//
// Two chains are built alike, block for block; one makes a block and the
// other applies it.
//
// (The Rust row has a fourth node, one that takes the producers' word for
// the proofs of the blocks it executes and makes no run: no node of this
// program is one.)
TEST_CASE("A node that applies a block holds its transactions to their budgets")
{
   using claim_gas::Pair;
   const Pair larger{.limit = 2'000'000'000, .setup = 60'000};
   // The chains, alike: each holds the burner and three codes that never
   // end, each looping in another place (the function its start section
   // names, its export `start`, `called`)
   struct Twin : Changing
   {
      std::array<Checksum256, 3> endless{chain.stored(moduleOf({.begin = forEver}, accepting)),
                                         chain.stored(moduleOf({.start = forEver}, accepting)),
                                         chain.stored(checker(forEver + accepting))};
   };
   const Claims least = burning(burnerFixed);
   const auto   one   = budgetFor({300'000});

   // A BLOCK WHOSE TRANSACTION CHANGES THE PAIR, made by a producer that
   // checked its proofs
   Twin producer;
   REQUIRE(producer.chain.take(producer.changes(larger, {300'000}, least(producer))) == Refused{});
   REQUIRE(producer.chain.last.has_value());
   const Block block = *producer.chain.last;
   REQUIRE(block.transactions.size() == 1);
   const auto record = producer.chain.record();
   CHECK(record.current.limit == larger.limit);
   CHECK(record.current.setup == larger.setup);
   // A node that applies it checks the proofs and takes the change
   {
      Twin follower;
      CHECK(follower.chain.apply(block, true) == Refused{});
      CHECK((follower.chain.record() == record));
   }
   // A node that runs the block's transactions with nothing handed of
   // their proofs refuses the block: the change is made by no
   // transaction whose proofs it checked
   {
      Twin unchecked;
      CHECK(unchecked.chain.apply(block, false) == Refused{changedByNoClaim});
   }

   // A BLOCK NO PRODUCER THAT HOLDS TO THE RULES MAKES is refused by the
   // node that applies it, with the text of the check. Each is made here
   // by a producer that did not check its transaction's proofs.
   auto refusedBlock = [&](const std::function<SignedTransaction(Twin&)>& trx)
   {
      Twin maker;
      REQUIRE(maker.chain.takeUnchecked(trx(maker)) == Refused{});
      REQUIRE(maker.chain.last.has_value());
      Twin       follower;
      const auto head    = follower.chain.headNumber();
      const auto refused = follower.chain.apply(*maker.chain.last, true);
      // the block is not applied
      CHECK(follower.chain.headNumber() == head);
      return refused;
   };
   // Code that never ends stops at the budget, wherever it loops: no
   // block holds a node for longer than its transactions state
   const char* const places[] = {"the start section", "the export start", "called"};
   for (std::size_t code = 0; code < 3; ++code)
   {
      INFO(places[code]);
      CHECK(refusedBlock(
                [&](Twin& on)
                { return runsTrx(on.chain.headSlot(), one, {{on.endless[code], aProof}}); }) ==
            Refused{over});
   }
   // A run one unit over its budget
   const auto most = leftBy(one, 1);
   CHECK(refusedBlock(
             [&](Twin& on)
             { return runsTrx(on.chain.headSlot(), one, {burns(on.burning, most - page + 1)}); }) ==
         Refused{over});
   // A budget under the setup of its claims; and a transaction with no
   // claim that states a budget: every transaction of a block is held
   // to the rule, also one with no claim
   CHECK(refusedBlock([&](Twin& on) { return runsTrx(on.chain.headSlot(), 0, least(on)); }) ==
         Refused{underSetup});
   CHECK(refusedBlock([&](Twin& on) { return runsTrx(on.chain.headSlot(), 1, {}); }) ==
         Refused{noClaim});
   // (and the same transaction within its budget is applied)
   {
      Twin maker;
      REQUIRE(maker.chain.take(runsTrx(maker.chain.headSlot(), one,
                                       {burns(maker.burning, most - page)})) == Refused{});
      REQUIRE(maker.chain.last.has_value());
      Twin follower;
      CHECK(follower.chain.apply(*maker.chain.last, true) == Refused{});
   }
}

// AT A BLOCK, BY POSITION (this file's own rows): the door of a block's
// transactions answers what each check left in the block's order
// (validateTransactionSignatures), and the run of the block's
// transactions takes the answer at each transaction's position
// (BlockContext::execAllInBlock). So each transaction of a block is held
// to its own proofs, wherever it stands in the block.
//
// The block of these rows has two transactions of one claim each. One
// changes the pair to a limit under which its budget (318) states 1,272
// and a page costs nothing; its run counted 1,272, which is within it.
// The other changes nothing; its run counted 1,273, which under the pair
// written would be over by a unit.
TEST_CASE("The transactions of a block take the checks of their proofs by position")
{
   using claim_gas::Pair;
   const Pair tight{.limit = 4 * 1'048'512, .setup = 0};
   REQUIRE(budgetFor({300'000}) == 318);
   // The two transactions, for a chain
   auto changing = [&](Changing& on) { return on.changes(tight, {300'000}, burning(1'272)(on)); };
   auto other    = [&](Changing& on)
   { return runsTrx(on.chain.headSlot(), budgetFor({300'000}), burning(1'273)(on)); };
   // The block a producer makes of them, the one that changes the pair
   // `first` or last: each is pushed with what the check of its own
   // proofs left
   auto made = [&](bool first)
   {
      Changing   producer;
      const auto a = changing(producer);
      const auto b = other(producer);
      REQUIRE(producer.chain.takeAll(first ? std::vector{a, b} : std::vector{b, a}) == Refused{});
      REQUIRE(producer.chain.last.has_value());
      REQUIRE(producer.chain.last->transactions.size() == 2);
      CHECK(producer.chain.record().current.limit == tight.limit);
      return *producer.chain.last;
   };
   using Checks = std::vector<BlockContext::ProofsChecked>;

   for (const bool first : {true, false})
   {
      INFO("the transaction that changes the pair is the block's " << (first ? "first" : "last"));
      const Block block = made(first);
      // A NODE THAT APPLIES THE BLOCK TAKES IT: the change is held to the
      // run of the transaction that makes it
      {
         Changing follower;
         CHECK(follower.chain.apply(block, true) == Refused{});
         const auto record = follower.chain.record();
         CHECK(record.current.limit == tight.limit);
         CHECK(record.current.setup == tight.setup);
      }
      // THE TWO CHECKS HANDED IN THE OTHER ORDER (by the test's own hand,
      // between the door and the run): the change is held to the run of
      // the other transaction, which is over under the pair written, and
      // the block is not applied
      {
         Changing   follower;
         const auto head = follower.chain.headNumber();
         CHECK(follower.chain.apply(block, true,
                                    [](Checks& checks) { std::swap(checks[0], checks[1]); }) ==
               Refused{notAcceptedUnder + over});
         CHECK(follower.chain.headNumber() == head);
         CHECK_FALSE(follower.chain.pairRow().has_value());
      }
   }

   // AS MANY CHECKS AS THE BLOCK HAS TRANSACTIONS, or the block is not
   // run: one fewer, one more, none of them
   const std::string notOneForEach =
       "the checks of a block's proofs are not one for each of its transactions";
   const Block block = made(true);
   {
      Changing   follower;
      const auto head = follower.chain.headNumber();
      CHECK(follower.chain.apply(block, true, [](Checks& checks) { checks.pop_back(); }) ==
            Refused{notOneForEach});
      CHECK(follower.chain.apply(block, true, [](Checks& checks)
                                 { checks.push_back(checks.back()); }) == Refused{notOneForEach});
      CHECK(follower.chain.apply(block, true, [](Checks& checks) { checks.clear(); }) ==
            Refused{notOneForEach});
      CHECK(follower.chain.headNumber() == head);
      // (and the same node applies the block with the checks as the door
      // answered them)
      CHECK(follower.chain.apply(block, true) == Refused{});
   }
}
