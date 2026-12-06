// The pool of execution memories and the threads that read it
// (gofractally/psibase#2409).
//
// A context's pool is read by other threads: the node's memory statistics
// (SharedState::linearMemorySpan, from the health sampler's thread once a
// second and from an HTTP thread for /native/admin/perf) walk every
// context's pool while the context's own thread executes. The pool was
// resized by that thread where an execution starts, with no lock the reader
// holds: when the size came to depend on the execution (64 slots for a
// transaction, 1056 for the node's own at the start of a block) a producer
// crashed within a minute.
//
// The pool is now made once with its context, at the size of the largest
// limits a chain can have, and never resized; a slot shows other threads a
// copy of what it has reserved, under the slot's own lock.
#include <psibase/BlockContext.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/TransactionContext.hpp>

#include <catch2/catch_test_macros.hpp>

#include <atomic>
#include <mutex>
#include <thread>
#include <vector>

using namespace psibase;

namespace
{
   SharedDatabase temporaryDatabase()
   {
      return SharedDatabase{
          {}, {1 << 26, 1 << 26, 1 << 26, 1 << 26}, psibase::storage::open_mode::temporary};
   }

   // Starts executions of every kind in `system`, as a node's thread does:
   // a transaction, the node's own transaction at the start of a block,
   // the verification of a proof, a query. Each reads its limits and starts
   // its count, which is where the pool was resized. There is no service to
   // run, so each fails at its first call, after that.
   void startExecutions(SystemContext& system, SharedDatabase& database)
   {
      BlockContext block{system, database.getHead(), database.createWriter(), true};
      Transaction  trx;
      trx.claims.push_back({.service = AccountNumber{"nobody"}});
      SignedTransaction signedTransaction{psio::shared_pssz<Transaction>{trx}, {{'p'}}};
      Transaction       start;
      start.actions.push_back(
          {.service = AccountNumber{"transact"}, .method = MethodNumber{"startBlock"}});
      SignedTransaction startOfBlock{psio::shared_pssz<Transaction>{start}, {}};
      for (int kind = 0; kind < 4; ++kind)
      {
         TransactionTrace   trace;
         TransactionContext tc{block, kind == 1 ? startOfBlock : signedTransaction, trace,
                               kind == 2   ? DbMode::verify()
                               : kind == 3 ? DbMode::rpc()
                                           : DbMode::transaction()};
         ActionTrace        atrace;
         try
         {
            if (kind < 2)
               tc.execTransaction();
            else if (kind == 2)
               tc.execVerifyProof(0);
            else
               tc.execServe(Action{.service = AccountNumber{"nobody"}}, atrace);
            FAIL("an execution with no service to run succeeded");
         }
         catch (const std::exception&)
         {
         }
      }
   }
}  // namespace

TEST_CASE("a context's pool of memories is made once and is not resized by an execution")
{
   ExecutionContext::registerHostFunctions();
   auto        database = temporaryDatabase();
   SharedState shared{database, WasmCache{4}};
   auto        system = shared.getSystemContext();

   // Room for the largest limits a chain can have, from the start
   const auto slots = system->executionMemories.size();
   REQUIRE(slots == WasmConfigRow::executionMemorySlots);
   REQUIRE(slots ==
           ConfigRow::servicesPerTransactionCeiling + WasmConfigRow::maxExecutionMemories);
   const auto* first = &system->executionMemories[0];
   const auto* last  = &system->executionMemories[slots - 1];

   for (int round = 0; round < 8; ++round)
   {
      startExecutions(*system, database);
      // Neither its length nor where its slots are has changed: before,
      // the length was 64 after a transaction and 1056 after the node's
      // own, and the slots moved.
      REQUIRE(system->executionMemories.size() == slots);
      REQUIRE(&system->executionMemories[0] == first);
      REQUIRE(&system->executionMemories[slots - 1] == last);
   }
   shared.addSystemContext(std::move(system));
}

TEST_CASE("the memory statistics are read while every context executes")
{
   ExecutionContext::registerHostFunctions();
   auto        database = temporaryDatabase();
   SharedState shared{database, WasmCache{4}};

   std::atomic<bool>          stop{false};
   std::atomic<std::uint64_t> reads{0};
   // The health sampler and the perf route
   std::vector<std::thread> readers;
   for (int i = 0; i < 2; ++i)
      readers.emplace_back(
          [&]
          {
             while (!stop.load(std::memory_order_relaxed))
             {
                // (With wasmtime a memory is its instance's: no slot has
                // a reservation of its own to show.)
                auto spans = shared.linearMemorySpan();
                for (auto span : spans)
                   if (span.empty())
                      std::abort();
                reads.fetch_add(1, std::memory_order_relaxed);
             }
          });
   // Threads that execute: each takes a context (new ones are made while
   // the readers walk the list) and starts executions of every kind in it.
   std::vector<std::thread> executors;
   for (int i = 0; i < 4; ++i)
      executors.emplace_back(
          [&]
          {
             for (int round = 0; round < 200; ++round)
             {
                auto system = shared.getSystemContext();
                startExecutions(*system, database);
                // Every other context is kept by its thread; the rest go
                // back to be taken again.
                if (round % 2)
                   shared.addSystemContext(std::move(system));
                else
                {
                   startExecutions(*system, database);
                   shared.addSystemContext(std::move(system));
                }
             }
          });
   for (auto& thread : executors)
      thread.join();
   // The readers have been reading all the while
   while (reads.load() < 100)
      std::this_thread::yield();
   stop = true;
   for (auto& thread : readers)
      thread.join();
   SUCCEED("read " << reads.load() << " times");
}

// How the pool was kept before, run on purpose: `ExecutionMemoriesTests
// "[.before]"`. One thread resizes a vector of slots between the two sizes
// the first version of the change gave an execution (64 and 1056), exactly
// as SystemContext::setNumMemories did; another walks it under a lock the
// first does not take, exactly as SharedState::linearMemorySpan did. It
// ends in a fault within seconds (a slot read after it was destroyed or
// moved), which is what the C++ producer did about a minute into
// rust-node-live-snapshot. Hidden: it is the reproduction, not a test that
// can pass.
TEST_CASE("before: the pool resized by an execution while the statistics read it", "[.before]")
{
   std::vector<ExecutionMemory> executionMemories;
   std::mutex                   sharedStateMutex;
   std::atomic<bool>            stop{false};
   auto setNumMemories = [&](std::size_t n)
   {
      if (n < executionMemories.size())
         executionMemories.resize(n);
      executionMemories.reserve(n);
      while (n > executionMemories.size())
         executionMemories.push_back({});
   };
   std::thread reader{[&]
                      {
                         while (!stop)
                         {
                            std::lock_guard                    lock{sharedStateMutex};
                            std::vector<std::span<const char>> result;
                            for (const auto& memory : executionMemories)
                               memory.appendSpans(result);
                         }
                      }};
   for (int execution = 0; execution < 2'000'000; ++execution)
      setNumMemories(execution % 2 ? 64 : 1056);
   stop = true;
   reader.join();
   FAIL("the reader survived two million resizes");
}
