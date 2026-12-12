#pragma once

// The index work of a block: its index requests, run for the index thread
// they are for (rust/node/psinode-native/INDEX-THREADS.md). The Rust node's
// twin is rust/node/psinode-native/src/index_threads.rs
// (Partition::run_requests, IndexThreads::trial). What an event comes to,
// and the gas it uses, are held to
// rust/node/psinode-native/tests/data/index-event-vectors.txt.

#include <psibase/SystemContext.hpp>
#include <psibase/db.hpp>
#include <psibase/indexRequests.hpp>

#include <array>
#include <atomic>
#include <cstdint>
#include <exception>
#include <functional>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <utility>
#include <vector>

namespace psibase
{
   /// A block's record of failed events while the block is indexed: one bit
   /// an event. A thread marks a failure with one atomic OR.
   class FailedBits
   {
     public:
      /// Room for the events a block may hold (maxBlockIndexEvents).
      static constexpr std::size_t numWords = 1024;
      void set(std::uint32_t event)
      {
         bits[event / 64].fetch_or(std::uint64_t{1} << (event % 64), std::memory_order_relaxed);
      }
      bool test(std::uint32_t event) const
      {
         return (bits[event / 64].load(std::memory_order_relaxed) >> (event % 64)) & 1;
      }
      /// What a block's record says (IndexRecord::failed), on a node that
      /// follows: before any of the block's events runs.
      void load(std::span<const std::uint64_t> words);
      /// The words that hold the bits of `count` events (IndexRecord::failed).
      std::vector<std::uint64_t> words(std::uint32_t count) const;

     private:
      std::array<std::atomic<std::uint64_t>, numWords> bits = {};
   };

   /// What the index work of one block is given.
   struct IndexBlock
   {
      BlockNum  blockNum = 0;
      BlockTime time     = {};
      /// The block is being produced here: this node sets the bit of an
      /// event that fails. Otherwise it holds the block to its record.
      bool producing = true;
      /// The state of the block before: what the block is built on.
      ConstRevisionPtr base;
      FailedBits       failed;
      /// The chain's root service when the block began
      /// (IndexConfigRow::eventRootService): thread 1 calls its `endBlock`
      /// after the block's last event, and its root is the header's.
      std::optional<AccountNumber> rootService;
      /// For a test: the engine fails under this event
      /// (TransactionContext::engineFailsNext).
      std::optional<std::uint32_t> engineFailsAt;
      /// For a test: the store fails under the first read or write of a
      /// row that is made for this event (Database::failNextStoreCall).
      std::optional<std::uint32_t> storageFailsAt;
   };

   /// What one index event took, as the thread that ran it measured.
   /// `failed` and `gasUsed` follow from the block and are the same on
   /// every node; the time is this node's own.
   struct IndexSample
   {
      std::uint32_t thread = 0;
      AccountNumber service;
      std::uint32_t eventNum  = 0;
      std::uint64_t gasStated = 0;
      std::uint64_t gasUsed   = 0;
      std::uint64_t ns        = 0;
      bool          failed    = false;
   };

   /// What an index thread hands back for a block.
   struct IndexResult
   {
      std::uint32_t thread = 0;
      /// The state with the thread's events database as the block leaves
      /// it. Null: nothing was stored, the database is the parent's.
      ConstRevisionPtr revision;
      /// What the chain's root service reported with indexSetRoot.
      std::optional<Checksum256> root;
      /// The block cannot be valid on this node, and why: its record and
      /// what happened here differ, or the thread could not run.
      std::optional<std::string> invalid;
      std::uint32_t              events = 0;
      std::uint32_t              failed = 0;
      /// Gas the thread's events used.
      std::uint64_t gasUsed = 0;
      /// Each event that ended or failed, in the order they ran.
      std::vector<IndexSample> samples;
      /// Instances of index services made for the block: one for a service
      /// and one more for each of its events that failed before its last.
      std::uint32_t instances = 0;
      /// The write log of the thread's events database for the block
      /// (Database::logWrites): every write that was kept, in the order
      /// made. It joins the block's own log, for the state delta.
      Database::WriteLog log;
   };

   /// Whether what an index event ended with is this node's failure and
   /// not the event's (INDEX-THREADS.md, "A node's own failure: the closed
   /// list"). These, and no other:
   ///
   /// * the store failed under a database call of the event
   ///   (`db.storeFailed()`): no room, an I/O error, a damaged file, a
   ///   write that was cancelled;
   /// * EngineFailure: the engine could not make an instance or reported
   ///   something that is not a wasm outcome;
   /// * TimeoutException, accounting::Cancelled and TransactionDeferred:
   ///   this node's clock, budget or queue. Nothing raises them for an
   ///   index event; if something did, it would not be the event's doing;
   /// * std::bad_alloc: this node's memory.
   ///
   /// Everything else is the event's failure, the same on every node: a
   /// trap (out of gas and stack overflow are traps), abortMessage, a host
   /// function's refusal, a missing export, no such service.
   bool isNodeFailure(const std::exception_ptr& error, const Database& db);

   /// The same list where the Database the code ran on is gone: the
   /// failure of its store is then a StoreFailure (ForkDb::verify makes
   /// it one). For a check a node makes of what it was given or holds: a
   /// failure of the node's own is no answer of the check (ForkDb.hpp,
   /// blockDataNotChecked).
   bool isNodeFailure(const std::exception_ptr& error);

   /// Whether the block of time `now` has rows to remove from the table of
   /// failed events of `thread`'s database as `database` has it (the block
   /// before's). Such a block is the thread's work even when it has no
   /// event for it.
   bool hasErasedIndexEvents(Database& database, std::uint32_t thread, BlockTime now);

   /// The state an index thread keeps from block to block: its system
   /// contexts, each with a module cache of its own, and its writers.
   /// Used by one thread, the one that first calls it.
   class IndexPartition
   {
     public:
      /// Makes a system context of the thread, on that thread. The
      /// argument: its services run under gas (threads 2 and 3), so its
      /// module cache is a metered one (WasmCache::metered). False for the
      /// thread of the services that cannot fail. Both are over the same
      /// database.
      using ContextFactory = std::function<std::unique_ptr<SystemContext>(bool metered)>;
      explicit IndexPartition(ContextFactory make);
      ~IndexPartition();

      /// The index requests of one block for one thread (1 to 3), in the
      /// order of their numbers, each in a database transaction of its
      /// own; then, on thread 1, the end of the block for the chain's root
      /// service; then the block's removals from the table of failed
      /// events.
      IndexResult runRequests(std::uint32_t                 thread,
                              IndexBlock&                   block,
                              std::span<const IndexRequest> requests);

      /// A trial run: these requests as a block of their own on `base`,
      /// each on the thread it names, as the node that produces a block
      /// would run them. Nothing it writes is kept. What each used is the
      /// producer's estimate and nothing more: another node's trial runs
      /// differ and nothing depends on them. Throws if a thread could not
      /// run (a node's own failure).
      std::vector<IndexSample> trial(
          ConstRevisionPtr                                            base,
          BlockNum                                                    blockNum,
          BlockTime                                                   time,
          std::span<const std::pair<std::uint32_t, IndexRequest>> requests);

     private:
      struct Context
      {
         std::unique_ptr<SystemContext>         system;
         WriterPtr                              writer;
         std::shared_ptr<storage::owned_writer> owned;
      };
      Context& context(bool metered);

      ContextFactory                        make;
      std::array<std::optional<Context>, 2> contexts;
   };
}  // namespace psibase
