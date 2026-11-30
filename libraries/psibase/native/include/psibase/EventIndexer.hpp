#pragma once

#include <psibase/UiEvents.hpp>
#include <psibase/db.hpp>

#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <functional>
#include <memory>
#include <mutex>
#include <span>
#include <thread>
#include <vector>

namespace psibase
{
   struct SystemContext;

   /// The history index of a chain, built off the chain's thread
   /// (gofractally/psibase#2311, section 4).
   ///
   /// The indexer is a node-local service (`x-index`): history is outside
   /// consensus in how long it is kept, and a node-local service may import
   /// the two host functions this needs without any of them being added to
   /// what every service is admitted against. One call of it runs for the
   /// length of a block, on this object's thread.
   ///
   /// At the start of the block the service registers a region of its own
   /// linear memory (`eventsRegion`) and waits (`eventsWait`). The chain
   /// thread writes each history event straight into that region as it is
   /// emitted: one copy, from the emitting service's memory into the
   /// indexer's. After each transaction that succeeded AND emitted, the
   /// chain thread says how far the region is the block's from now on, and
   /// the indexer, which reads it in place, is woken: it is at most one
   /// transaction behind. A transaction that fails leaves bytes past that
   /// mark, which the next one overwrites; the indexer never sees them.
   ///
   /// Records in the region, one after another:
   ///   [u32 size of the event][u64 service][the packed UiEvent]
   ///
   /// The region does not move while it is registered: the service
   /// reserves it before it registers it, and the engine keeps an
   /// instance's memory where it is (wasmtime reserves the whole address
   /// range of a 32-bit memory up front; the JIT engines do the same for
   /// their guard pages). The service hands the region to every wait
   /// again, and a region that is somewhere else ends the call.
   ///
   /// When the region is full the chain thread waits until the indexer
   /// has read what is the block's, moves what is not yet the block's to
   /// the front, and goes on: back-pressure inside a block. A transaction
   /// that emits more than the whole region holds keeps the rest on the
   /// node's side until it succeeds; then they go through the region a
   /// part at a time. Nothing is dropped.
   ///
   /// The index is in the block's own history database (`DbId::writeOnly`)
   /// and is part of the block's revision: it forks, is saved and is read
   /// with the block's state. The indexer works in a Database of its own on
   /// the block's base revision, with an engine write session of its own.
   /// At the end of the block the chain thread waits until the indexer has
   /// finished (that is the back-pressure), takes the tree it built, and
   /// puts its own few changes to that database on top
   /// (Database::adoptRoot). A block that is abandoned takes its index with
   /// it.
   ///
   /// One block at a time: a chain builds or validates one block at a time.
   class EventIndexer
   {
     public:
      using MakeContext = std::function<std::unique_ptr<SystemContext>()>;
      /// What runs the indexer for one block, on the indexer's thread: it
      /// registers a region and waits until the block is over. The node's
      /// runs the `x-index` service; a test may give its own.
      using Runner = std::function<void(EventIndexer&, BlockNum, ConstRevisionPtr base)>;
      /// `makeContext` is called once, on the indexer's thread
      explicit EventIndexer(MakeContext makeContext);
      explicit EventIndexer(Runner runner);
      ~EventIndexer();
      EventIndexer(const EventIndexer&)            = delete;
      EventIndexer& operator=(const EventIndexer&) = delete;

      // The chain thread. A block is named by the number begin returns;
      // the other calls do nothing for a block that is no longer current.

      /// A block starts on `base`.
      std::uint64_t begin(BlockNum blockNum, ConstRevisionPtr base);
      /// A history event was emitted: it is copied into the indexer's
      /// region. Waits for the region if the indexer has not registered
      /// it yet, and for room if it is full.
      void write(std::uint64_t block, AccountNumber service, std::span<const char> event);
      /// Where the block's writing stands, for a transaction to return to
      std::uint64_t position(std::uint64_t block) const
      {
         if (block != current)
            return 0;
         return spill.empty() ? shifted + written : spillBase + spill.size();
      }
      /// A transaction failed: what was written since `position` is not
      /// the block's.
      void rollback(std::uint64_t block, std::uint64_t position);
      /// A transaction succeeded: what was written is the block's from now
      /// on. The indexer is woken only if something was.
      void publish(std::uint64_t block);
      /// The block is complete. Waits until its events are indexed.
      /// Returns the revision that holds the index, or nothing if the
      /// block has no index (the indexer could not run, which is logged).
      ConstRevisionPtr finish(std::uint64_t block);
      /// The block is dropped. Returns once the indexer has let go of it.
      void abandon(std::uint64_t block);

      /// The longest the chain thread waits for the indexer before the
      /// process is stopped with a message that says which wait it was.
      /// None by default. A tester sets it, so that a mistake in this
      /// hand-off fails a test instead of hanging it.
      std::chrono::seconds waitLimit{0};

      // The indexer's thread, from inside the call that runs for the
      // block (the `eventsRegion` and `eventsWait` host functions).

      /// The region events of this block are written into.
      void registerRegion(char* data, std::uint32_t size);
      /// `consumed`: how far the caller has read. Returns how far the
      /// region is the block's, once that is further; `finished` once the
      /// block is over and everything was read; `restart` after the chain
      /// thread moved the region's contents to the front (the caller reads
      /// from 0 again); `abandoned` if the block was dropped. Throws if
      /// `data` is not where the registered region is.
      static constexpr std::int64_t finished  = -1;
      static constexpr std::int64_t abandoned = -2;
      static constexpr std::int64_t restart   = -3;
      std::int64_t waitEvents(const char* data, std::uint32_t consumed);
      /// The call is over, however it ended: nothing is written into the
      /// region from here on. Before the instance's memory goes.
      void releaseRegion();
      /// The tree the call built, to be handed to the chain thread
      void setResult(ConstRevisionPtr built);

     private:
      void run();
      void start();

      MakeContext             makeContext;
      Runner                  runner;
      std::mutex              mutex;
      std::condition_variable wake;  // the indexer
      std::condition_variable done;  // the chain thread
      // Waits for the indexer to be done with `block`. Holds `l`.
      void waitDone(std::unique_lock<std::mutex>& l, std::uint64_t block, const char* what);
      // Waits on `done` until `pred`, within the limit. Holds `l`.
      template <typename P>
      void waitFor(std::unique_lock<std::mutex>& l, const char* what, P&& pred);
      // The chain thread drops `block`. Holds `l`.
      void drop(std::unique_lock<std::mutex>& l, std::uint64_t block, const char* what);

      std::uint64_t    current   = 0;  // the chain's block; 0: none
      std::uint64_t    lastBlock = 0;
      // The block the indexer's thread is on (0: none) and the last one
      // it, or the chain thread in its place, is done with. A block the
      // indexer never took up is done when the chain thread says so.
      std::uint64_t    working   = 0;
      std::uint64_t    completed = 0;
      BlockNum         blockNum  = 0;
      ConstRevisionPtr base;
      bool             finishing = false;
      bool             stopping  = false;
      ConstRevisionPtr result;

      // The region. `region` is set by the indexer's thread and read by
      // the chain's, under the mutex; `regionState` says without it
      // whether there is one.
      enum : int
      {
         regionPending,  // the indexer has not said yet
         regionReady,
         regionNone,  // this block is not indexed
      };
      std::atomic<int> regionState{regionNone};
      char*            region    = nullptr;
      std::uint32_t    capacity  = 0;
      std::uint32_t    committed = 0;      // the block's, as the indexer may read
      std::uint32_t    epoch     = 0;      // bumped when the contents move
      bool             wantRoom  = false;  // the chain thread waits for the indexer to catch up
      bool             parked    = false;  // the indexer has, and waits for the move
      // The chain thread's own
      std::uint32_t written      = 0;
      std::uint64_t shifted      = 0;  // bytes that left the front of the region
      std::uint32_t committedOwn = 0;
      // Events of a transaction that has emitted more than the whole
      // region holds, as records, until the transaction succeeds
      std::vector<char> spill;
      std::uint64_t     spillBase = 0;  // the position its first byte stands for
      // Waits for the indexer to have read what is the block's and moves
      // the rest to the front. False: the block is no longer indexed.
      bool makeRoom(std::unique_lock<std::mutex>& l);
      void drainSpill(std::unique_lock<std::mutex>& l);

      std::thread thread;
   };
}  // namespace psibase
