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
   /// The indexer is the second reader of the node's event ring
   /// (UiEvents.hpp). The chain thread writes each event once, into the
   /// ring, and does nothing else for the indexer: after a transaction
   /// that succeeded it stores how far the ring is published and wakes
   /// whichever reader sleeps. A transaction that fails takes the ring's
   /// tail back; the indexer never sees it.
   ///
   /// At the start of the block the service registers a region of its own
   /// linear memory (`eventsRegion`) and waits (`eventsWait`). The wait,
   /// on the indexer's own thread, copies the history events published
   /// since it last looked out of the ring into that region, and returns
   /// how far the region is filled. Records in the region, one after
   /// another:
   ///   [u32 size of the event][u64 service][the packed UiEvent]
   /// When the region is full and all of it was read, the wait says
   /// `restart` and fills it again from its front.
   ///
   /// The indexer is never skipped and never loses an event: while a
   /// block is indexed its history events are always written, the ring's
   /// writer waits rather than come round to what the indexer has not
   /// read, and at the end of the block the chain thread waits until the
   /// indexer has finished.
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

      /// A block starts on `base`. Its events are written through `block`
      /// into the ring of `hub`, which stays until the block is finished
      /// or abandoned here.
      std::uint64_t begin(BlockNum         blockNum,
                          ConstRevisionPtr base,
                          UiEventHub&      hub,
                          UiEventBlock&    events);
      /// The block is complete: what it emitted and has not published is
      /// published now (through the block's handle, by the caller, before
      /// this: see BlockContext). Waits until its events are indexed.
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

      /// The region events of this block are copied into.
      void registerRegion(char* data, std::uint32_t size);
      /// `consumed`: how far the caller has read. Returns how far the
      /// region is filled, once that is further; `finished` once the
      /// block is over and everything was read; `restart` when the region
      /// was full and is filled again from its front (the caller reads
      /// from 0 again); `abandoned` if the block was dropped. Throws if
      /// `data` is not where the registered region is.
      static constexpr std::int64_t finished  = -1;
      static constexpr std::int64_t abandoned = -2;
      static constexpr std::int64_t restart   = -3;
      std::int64_t waitEvents(const char* data, std::uint32_t consumed);
      /// The call is over, however it ended: nothing is copied into the
      /// region from here on.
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

      // The ring the current block's events are in (set by begin, under
      // the mutex), and where the block's records end once it is finishing
      UiEventHub*   hub = nullptr;
      std::uint64_t end = 0;
      // The region: the indexer thread's own
      char*         region   = nullptr;
      std::uint32_t capacity = 0;
      std::uint32_t filled   = 0;

      // What the debug line of the last block said was waited so far
      struct Said
      {
         std::uint64_t lag = 0, room = 0, dispatch = 0;
      } said;

      std::thread thread;
   };
}  // namespace psibase
