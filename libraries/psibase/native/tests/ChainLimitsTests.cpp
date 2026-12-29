// THE LIMITS A NODE RUNS CODE UNDER, AND WHERE THEY ARE HELD
// (doc/consensus/claims-build.md, 4.1, "The limits for proofs", and 4.3,
// "Where limits are held"; chainLimits.hpp).
//
// 1. What limits a table may hold (limitsRefusal): the words of the
//    first rule that fails and their order, for the limits for proofs
//    and for those of transactions, and the same of a row as bytes
//    (wasmConfigRowRefusal) and of a row a state delta gives
//    (verifyNativeRowOfDelta).
// 2. What a missing row means (wasmConfigOf): the default of the table,
//    8 pages for proofs, for every execution that reads its limits.
// 3. The limits a consensus announces (announcedLimitsRefusal), the
//    node's own state (checkOwnStateLimits) and the state of a snapshot
//    (verifyStateLimits).
//
// The cases are those of the Rust node's tests of the same functions:
// the_default_limits_pass_their_own_check
// (rust/node/psinode-native/src/header_validation.rs), announced_limits
// (rust/node/psinode-native/tests/replaced_change.rs) and, in
// rust/node/psinode-native/tests/native_functions.rs,
// a_chain_holds_its_limits_for_proofs_to_512_pages,
// a_chain_holds_its_limits_for_proofs_to_a_table_of_8192_elements and
// limits_are_not_written_with_less_stack_than_an_entry_costs. Those put a
// row by a service and run a claim's code; here the functions are asked.
// What a service's put, a header and a block's end make of them is in
// libraries/net/test/test_consensus_change.cpp.
#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/Failure.hpp>
#include <psibase/NativeFunctions.hpp>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/chainLimits.hpp>
#include <psibase/nativeTables.hpp>

#include <catch2/catch_test_macros.hpp>

#include <functional>
#include <optional>
#include <string>
#include <vector>

using namespace psibase;

namespace
{
   using Words = std::optional<std::string>;

   SharedDatabase temporaryDatabase()
   {
      return SharedDatabase{
          {}, {1 << 26, 1 << 26, 1 << 26, 1 << 26}, psibase::storage::open_mode::temporary};
   }

   // Limits, as a change of the default of a table, and what each table
   // says of them: nothing, or the words.
   struct Limits
   {
      const char*                         what;
      std::function<void(WasmConfigRow&)> change;
      Words                               forProofs;
      Words                               forTransactions;
   };

   std::vector<Limits> limits()
   {
      const auto pages = [](std::uint32_t n)
      { return [n](WasmConfigRow& row) { row.vmOptions.max_pages = n; }; };
      const auto elements = [](std::uint32_t n)
      { return [n](WasmConfigRow& row) { row.vmOptions.max_table_elements = n; }; };
      const auto stack = [](std::uint32_t n)
      { return [n](WasmConfigRow& row) { row.vmOptions.max_stack_bytes = n; }; };
      const auto memories = [](std::uint32_t n)
      { return [n](WasmConfigRow& row) { row.numExecutionMemories = n; }; };
      const auto both =
          [](std::function<void(WasmConfigRow&)> a, std::function<void(WasmConfigRow&)> b)
      {
         return [a, b](WasmConfigRow& row)
         {
            a(row);
            b(row);
         };
      };
      return {
          {"the default", [](WasmConfigRow&) {}, {}, {}},
          {"one more execution memory", memories(33), {}, {}},
          {"the stack at the floor of a claim's entry, a table of fewer elements",
           both(stack(48), elements(4'096)),
           {},
           {}},
          // (the elements of a table: the limits for proofs have a
          // ceiling of their own, 8,192, which is the default; every
          // table of limits has one of 65,536)
          {"as many elements as the limits for proofs may allow a table", elements(8'192), {}, {}},
          {"one element more than the limits for proofs may allow a table",
           elements(8'193),
           "wasm configuration for proofs: max_table_elements is 8193, above its ceiling of 8192",
           {}},
          {"a table of as many elements as the limits for transactions may allow",
           elements(65'536),
           "wasm configuration for proofs: max_table_elements is 65536, above its ceiling of 8192",
           {}},
          {"a table over the ceiling of every table", elements(65'537),
           "wasm configuration: max_table_elements is 65537, above its ceiling of 65536",
           "wasm configuration: max_table_elements is 65537, above its ceiling of 65536"},
          // (the pages of memory: the limits for proofs have a ceiling
          // of their own, 512, where a memory has room for 65,536)
          {"the pages of the default of the proofs' table", pages(8), {}, {}},
          {"as many pages as the limits for proofs may allow", pages(512), {}, {}},
          {"one page more than the limits for proofs may allow",
           pages(513),
           "wasm configuration for proofs: max_pages is 513, above its ceiling of 512",
           {}},
          {"as many pages as a memory has",
           pages(65'536),
           "wasm configuration for proofs: max_pages is 65536, above its ceiling of 512",
           {}},
          {"more pages than a memory has", pages(65'537),
           "wasm configuration: max_pages is 65537, above its ceiling of 65536",
           "wasm configuration: max_pages is 65537, above its ceiling of 65536"},
          // (the floor of the stack: what an entry of a run under the
          // table costs at the least)
          {"no stack", stack(0), "wasm configuration: max_stack_bytes is 0, under its floor of 48",
           "wasm configuration: max_stack_bytes is 0, under its floor of 24"},
          {"a byte less stack than the entry of a service costs", stack(23),
           "wasm configuration: max_stack_bytes is 23, under its floor of 48",
           "wasm configuration: max_stack_bytes is 23, under its floor of 24"},
          {"the stack the entry of a service costs",
           stack(24),
           "wasm configuration: max_stack_bytes is 24, under its floor of 48",
           {}},
          {"a byte less stack than the entry of a claim's code costs",
           stack(47),
           "wasm configuration: max_stack_bytes is 47, under its floor of 48",
           {}},
          {"no execution memory", memories(0),
           "numExecutionMemories too small for a service to run",
           "numExecutionMemories too small for a service to run"},
          {"more execution memories than a node has room for", memories(65),
           "numExecutionMemories too big", "numExecutionMemories too big"},
          // TWO FAULTS: the order of the rules.
          // (the ceilings are asked before the floor)
          {"no stack and more pages than a memory has", both(stack(0), pages(65'537)),
           "wasm configuration: max_pages is 65537, above its ceiling of 65536",
           "wasm configuration: max_pages is 65537, above its ceiling of 65536"},
          // (the ceilings every table has before those of the proofs)
          {"a table over the ceiling of every table and a page more than proofs may have",
           both(elements(65'537), pages(513)),
           "wasm configuration: max_table_elements is 65537, above its ceiling of 65536",
           "wasm configuration: max_table_elements is 65537, above its ceiling of 65536"},
          // (of the proofs' own, the pages before the elements)
          {"a page and an element more than the limits for proofs may allow",
           both(pages(513), elements(8'193)),
           "wasm configuration for proofs: max_pages is 513, above its ceiling of 512",
           {}},
          // (the proofs' own ceilings before the floor)
          {"an element more than the limits for proofs may allow and no stack",
           both(elements(8'193), stack(0)),
           "wasm configuration for proofs: max_table_elements is 8193, above its ceiling of 8192",
           "wasm configuration: max_stack_bytes is 0, under its floor of 24"},
          // (the execution memories before everything)
          {"no execution memory and no stack", both(memories(0), stack(0)),
           "numExecutionMemories too small for a service to run",
           "numExecutionMemories too small for a service to run"},
      };
   }

   WasmConfigRow rowOf(NativeTableNum table, const Limits& limits)
   {
      auto row = WasmConfigRow::defaultFor(table);
      limits.change(row);
      return row;
   }

   BlockHeaderWasmConfig announcing(const Limits& limits)
   {
      const auto row = rowOf(proofWasmConfigTable, limits);
      return {.numExecutionMemories = row.numExecutionMemories, .vmOptions = row.vmOptions};
   }

   std::vector<char> keyOf(NativeTableNum table)
   {
      const auto key = psio::to_key(WasmConfigRow::key(table));
      return std::vector<char>(key.begin(), key.end());
   }

   // What `f` fails with: the words, and whether the failure is of the
   // type `Kind`. Nothing where it does not fail.
   template <typename Kind>
   Words failure(const std::function<void()>& f)
   {
      try
      {
         f();
      }
      catch (const Kind& e)
      {
         return std::string(e.what());
      }
      catch (const std::exception& e)
      {
         return std::string("a failure of another kind: ") + e.what();
      }
      return {};
   }
}  // namespace

TEST_CASE("the default limits pass their own check", "[limits]")
{
   // A table with no row of limits has the default of that table, and a
   // chain whose state has no row for proofs announces the proofs'
   // default in its headers. So what no row means must itself be limits
   // a block could have written, in both tables: else a chain that never
   // wrote limits would be one whose headers no node takes.
   for (auto table : {transactionWasmConfigTable, proofWasmConfigTable})
   {
      const auto row = WasmConfigRow::defaultFor(table);
      CHECK(limitsRefusal(table, row) == Words{});
      // (and as the bytes of a row)
      CHECK(wasmConfigRowRefusal(table, keyOf(table), psio::to_pssz(row)) == Words{});
   }
   // The library's function: the type's defaults, but for the pages of
   // the limits for proofs
   const WasmConfigRow plain;
   CHECK(plain.vmOptions.max_pages == 512);
   auto forProofs                = plain;
   forProofs.vmOptions.max_pages = 8;
   const auto ofProofs           = WasmConfigRow::defaultFor(proofWasmConfigTable);
   const auto ofTransactions     = WasmConfigRow::defaultFor(transactionWasmConfigTable);
   CHECK(ofProofs.numExecutionMemories == forProofs.numExecutionMemories);
   CHECK(ofProofs.vmOptions == forProofs.vmOptions);
   CHECK(ofTransactions.numExecutionMemories == plain.numExecutionMemories);
   CHECK(ofTransactions.vmOptions == plain.vmOptions);
   // The ceiling of a table's elements is the default of the member, in
   // both tables
   CHECK(plain.vmOptions.max_table_elements == proofTableElementsCeiling);
   CHECK(proofPagesCeiling == 512);
   CHECK(proofTableElementsCeiling == 8'192);
   // As a header announces it, a change from the consensus a chain starts
   // with (which is not the default: every member is zero)
   const BlockHeaderWasmConfig none;
   const BlockHeaderWasmConfig announced{.numExecutionMemories = ofProofs.numExecutionMemories,
                                         .vmOptions            = ofProofs.vmOptions};
   CHECK(announced != none);
   CHECK(announcedLimitsRefusal(none, announced) == Words{});
   // (the rule's other two sentences: the limits in force are not asked
   // again, whatever they are; and no chain goes back to none)
   CHECK(announcedLimitsRefusal(none, none) == Words{});
   CHECK(announcedLimitsRefusal(announced, none) ==
         Words{"numExecutionMemories too small for a service to run"});
}

TEST_CASE("what limits a table may hold: the words and their order", "[limits]")
{
   REQUIRE(proofStackFloor == 48);
   REQUIRE(serviceStackFloor == 24);
   for (const auto& limits : limits())
   {
      INFO(limits.what);
      for (auto table : {proofWasmConfigTable, transactionWasmConfigTable})
      {
         INFO("table " << table);
         const auto& expected =
             table == proofWasmConfigTable ? limits.forProofs : limits.forTransactions;
         const auto row = rowOf(table, limits);
         CHECK(limitsRefusal(table, row) == expected);
         // The row as bytes
         const auto key   = keyOf(table);
         const auto value = psio::to_pssz(row);
         CHECK(wasmConfigRowRefusal(table, key, value) == expected);
         // The row as a state delta gives it: the same words, as the
         // argument's failure
         std::optional<Cause> cause;
         const auto           ofDelta = failure<Failure>(
             [&]
             {
                try
                {
                   verifyNativeRowOfDelta(key, value);
                }
                catch (const Failure& e)
                {
                   cause = e.cause;
                   throw;
                }
             });
         CHECK(ofDelta == expected);
         CHECK(cause == (expected ? std::optional{Cause::argument} : std::nullopt));
      }
   }
   // The form of the row and its key come before its limits
   const auto row = psio::to_pssz(WasmConfigRow::defaultFor(proofWasmConfigTable));
   CHECK(wasmConfigRowRefusal(proofWasmConfigTable, keyOf(transactionWasmConfigTable), row) ==
         Words{"WasmConfigRow has incorrect key"});
   auto cut = row;
   cut.pop_back();
   CHECK(wasmConfigRowRefusal(proofWasmConfigTable, keyOf(proofWasmConfigTable), cut) ==
         Words{"WasmConfigRow has invalid format"});
   CHECK(wasmConfigRowRefusal(proofWasmConfigTable, keyOf(transactionWasmConfigTable), cut) ==
         Words{"WasmConfigRow has invalid format"});
}

TEST_CASE("limits a consensus announces are held where they change", "[limits]")
{
   const BlockHeaderWasmConfig none;
   const auto                  inForce = announcing(limits().front());
   REQUIRE(inForce.vmOptions.max_pages == 8);
   for (const auto& limits : limits())
   {
      INFO(limits.what);
      const auto announced = announcing(limits);
      // A change, from the limits a chain starts with and from those of
      // a chain that wrote none: the words of the write of the row
      CHECK(announcedLimitsRefusal(none, announced) == limits.forProofs);
      CHECK(announcedLimitsRefusal(inForce, announced) ==
            (announced == inForce ? Words{} : limits.forProofs));
      // The limits in force are not asked again, whatever they are
      CHECK(announcedLimitsRefusal(announced, announced) == Words{});
      // THE NODE'S OWN STATE: limits no block could have written are the
      // node's own failure, with the words of the check
      const auto own = failure<StoreFailure>([&] { checkOwnStateLimits(announced); });
      CHECK(own == (limits.forProofs
                        ? Words{std::string(stateLimitsNoBlockWrote) + *limits.forProofs}
                        : Words{}));
   }
   // A consensus that announces no limits (every member zero) is the one
   // a chain starts with: such a state has changed nothing
   CHECK(failure<StoreFailure>([&] { checkOwnStateLimits(none); }) == Words{});
   CHECK(stateLimitsNoBlockWrote ==
         "the state holds limits for proofs that no block could have written: ");
}

TEST_CASE("the limits for proofs allow 8 pages where a chain wrote none", "[limits]")
{
   ExecutionContext::registerHostFunctions();
   auto        database = temporaryDatabase();
   SharedState shared{database, WasmCache{4}};
   auto        system = shared.getSystemContext();
   {
      BlockContext block{*system, database.getHead(), database.createWriter(), true};
      // What an execution of each kind has as its limits. There is no
      // service to run, so each fails at its first call, after it has
      // read them.
      Transaction trx;
      // (a claim whose 32 bytes are the hash of no code a chain holds)
      Claim nobody;
      nobody.verifier[0] = 1;
      trx.claims.push_back(nobody);
      SignedTransaction signedTransaction{psio::shared_pssz<Transaction>{trx}, {{'p'}}};
      enum Kind
      {
         transaction,
         proof,
         query,
         actionOfATransaction,
         actionOfAProof,
      };
      const auto limitsOf = [&](Kind kind)
      {
         TransactionTrace   trace;
         TransactionContext tc{block, signedTransaction, trace,
                               kind == proof || kind == actionOfAProof ? DbMode::verify()
                               : kind == query                         ? DbMode::rpc()
                                                                       : DbMode::transaction()};
         ActionTrace        atrace;
         const Action       action{.service = AccountNumber{"nobody"}};
         try
         {
            if (kind == transaction)
               tc.execTransaction();
            else if (kind == proof)
               // (the proof of a claim, as the node checks one whose
               // signed hash it has)
               tc.execVerifyProof(Checksum256{}, trx.claims[0], std::vector<char>{'p'});
            else if (kind == query)
               tc.execServe(action, atrace);
            else
               tc.execNonTrxAction(0, action, atrace);
            FAIL("an execution with no service to run succeeded");
         }
         catch (const std::exception&)
         {
         }
         return tc.getWasmConfig();
      };
      const auto same = [](const WasmConfigRow& a, const WasmConfigRow& b)
      { return a.numExecutionMemories == b.numExecutionMemories && a.vmOptions == b.vmOptions; };
      // The chain holds neither row
      for (auto table : {proofWasmConfigTable, transactionWasmConfigTable})
      {
         CHECK(!block.db.kvGet<WasmConfigRow>(WasmConfigRow::db, WasmConfigRow::key(table)));
         CHECK(same(wasmConfigOf(block.db, table), WasmConfigRow::defaultFor(table)));
      }
      CHECK(wasmConfigOf(block.db, proofWasmConfigTable).vmOptions.max_pages == 8);
      CHECK(wasmConfigOf(block.db, transactionWasmConfigTable).vmOptions.max_pages == 512);
      // A missing row has that one meaning for every reader
      for (auto kind : {proof, actionOfAProof})
      {
         INFO("kind " << kind);
         CHECK(limitsOf(kind).vmOptions.max_pages == 8);
         CHECK(same(limitsOf(kind), WasmConfigRow::defaultFor(proofWasmConfigTable)));
      }
      for (auto kind : {transaction, query, actionOfATransaction})
      {
         INFO("kind " << kind);
         CHECK(limitsOf(kind).vmOptions.max_pages == 512);
         CHECK(same(limitsOf(kind), WasmConfigRow::defaultFor(transactionWasmConfigTable)));
      }
      // A chain that wrote them has what it wrote, each table its own
      auto ofProofs                       = WasmConfigRow::defaultFor(proofWasmConfigTable);
      ofProofs.vmOptions.max_pages        = 16;
      ofProofs.numExecutionMemories       = 3;
      auto ofTransactions                 = WasmConfigRow::defaultFor(transactionWasmConfigTable);
      ofTransactions.vmOptions.max_pages  = 64;
      ofTransactions.numExecutionMemories = 5;
      block.db.kvPut(WasmConfigRow::db, WasmConfigRow::key(proofWasmConfigTable), ofProofs);
      block.db.kvPut(WasmConfigRow::db, WasmConfigRow::key(transactionWasmConfigTable),
                     ofTransactions);
      CHECK(same(wasmConfigOf(block.db, proofWasmConfigTable), ofProofs));
      CHECK(same(wasmConfigOf(block.db, transactionWasmConfigTable), ofTransactions));
      for (auto kind : {proof, actionOfAProof})
         CHECK(same(limitsOf(kind), ofProofs));
      for (auto kind : {transaction, query, actionOfATransaction})
         CHECK(same(limitsOf(kind), ofTransactions));
   }
   shared.addSystemContext(std::move(system));
}

TEST_CASE("the limits of a snapshot's state are held to what a block could have written",
          "[limits][snapshot]")
{
   auto       database = temporaryDatabase();
   const auto writer   = database.createWriter();
   // What the node says of a state with the rows `put` writes into it:
   // nothing, or the refusal. (The rows are put by the test's own hand,
   // as the rows of a snapshot are stored as they come.)
   const auto held = [&](const std::function<void(Database&)>& put)
   {
      Database state{database, database.emptyRevision()};
      auto     session = state.startWrite(writer);
      put(state);
      return failure<std::runtime_error>([&] { verifyStateLimits(state); });
   };
   const auto refused = [](const std::string& words)
   { return Words{std::string(snapshotLimitsNoBlockWrote) + words}; };
   CHECK(snapshotLimitsNoBlockWrote == "Snapshot holds limits no block could have written: ");
   const auto putRow = [](Database& state, NativeTableNum table, const WasmConfigRow& row)
   { state.kvPut(WasmConfigRow::db, WasmConfigRow::key(table), row); };
   const auto putStatus = [](Database& state, const StatusRow& status)
   { state.kvPut(StatusRow::db, statusKey(), status); };

   // A state with no row of limits has the default of each table, and one
   // with no status row has nothing to ask here
   CHECK(held([](Database&) {}) == Words{});
   // THE TWO ROWS OF LIMITS, each as the bytes the snapshot has
   for (const auto& limits : limits())
   {
      INFO(limits.what);
      for (auto table : {proofWasmConfigTable, transactionWasmConfigTable})
      {
         INFO("table " << table);
         const auto& words =
             table == proofWasmConfigTable ? limits.forProofs : limits.forTransactions;
         CHECK(held([&](Database& state) { putRow(state, table, rowOf(table, limits)); }) ==
               (words ? refused(*words) : Words{}));
      }
   }
   // (a row that is no row of limits)
   CHECK(held(
             [&](Database& state)
             {
                const auto        key = keyOf(proofWasmConfigTable);
                std::vector<char> bytes{1, 2, 3};
                state.kvPutRaw(DbId::native, key, bytes);
             }) == refused("WasmConfigRow has invalid format"));
   // (both rows with a fault: the limits for transactions are asked
   // first)
   CHECK(held(
             [&](Database& state)
             {
                auto ofTransactions = WasmConfigRow::defaultFor(transactionWasmConfigTable);
                ofTransactions.numExecutionMemories = 0;
                auto ofProofs                = WasmConfigRow::defaultFor(proofWasmConfigTable);
                ofProofs.vmOptions.max_pages = 513;
                putRow(state, transactionWasmConfigTable, ofTransactions);
                putRow(state, proofWasmConfigTable, ofProofs);
             }) == refused("numExecutionMemories too small for a service to run"));

   // THE LIMITS FOR PROOFS ITS CONSENSUS ANNOUNCES, those in office and
   // those of a change that is pending, each as a change from the limits
   // a chain starts with
   CHECK(held([&](Database& state) { putStatus(state, StatusRow{}); }) == Words{});
   for (const auto& limits : limits())
   {
      INFO(limits.what);
      const auto expected = limits.forProofs ? refused(*limits.forProofs) : Words{};
      CHECK(held(
                [&](Database& state)
                {
                   StatusRow status;
                   status.consensus.current.wasmConfig = announcing(limits);
                   putStatus(state, status);
                }) == expected);
      CHECK(held(
                [&](Database& state)
                {
                   StatusRow status;
                   status.consensus.current.wasmConfig = announcing(::limits().front());
                   status.consensus.next = PendingConsensus{status.consensus.current, 7};
                   status.consensus.next->consensus.wasmConfig = announcing(limits);
                   putStatus(state, status);
                }) == expected);
   }
   // (the rows pass and the consensus does not: the rows are asked first,
   // and a state is not taken for its rows alone)
   CHECK(held(
             [&](Database& state)
             {
                putRow(state, proofWasmConfigTable,
                       WasmConfigRow::defaultFor(proofWasmConfigTable));
                StatusRow status;
                status.consensus.current.wasmConfig.numExecutionMemories = 1;
                putStatus(state, status);
             }) == refused("wasm configuration: max_stack_bytes is 0, under its floor of 48"));
   // (a status row that is no status row is a peer's bytes, and is read
   // as such)
   CHECK(held(
             [&](Database& state)
             {
                std::vector<char> bytes{1, 2, 3};
                state.kvPutRaw(StatusRow::db, psio::to_key(statusKey()), bytes);
             }) == Words{"The status row of the snapshot is not a status row"});
}
