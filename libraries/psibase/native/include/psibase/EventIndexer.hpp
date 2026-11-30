#pragma once

#include <psibase/UiEvents.hpp>
#include <psibase/db.hpp>

#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <functional>
#include <memory>
#include <mutex>
#include <thread>

namespace psibase
{
   struct SystemContext;

   /// The history index of a chain, built off the chain's thread
   /// (gofractally/psibase#2311, section 4).
   ///
   /// The chain thread executes a block and emits events into the block's
   /// buffer. This object's thread follows it, at most one transaction
   /// behind: each time a transaction succeeds the chain thread publishes
   /// how many events the buffer holds, and the indexer gives the history
   /// events among the new ones to the `events` service, which stores and
   /// indexes them. It never sees an event of a transaction that failed and
   /// never goes backward inside a block.
   ///
   /// The index is in the block's own history database (`DbId::writeOnly`)
   /// and is part of the block's revision: it forks, is saved and is read
   /// with the block's state. The indexer works in a Database of its own on
   /// the block's base revision. At the end of the block the chain thread
   /// waits until the indexer has finished (that is the back-pressure),
   /// takes the tree it built, and puts its own few changes to that
   /// database on top (Database::adoptRoot). A block that is abandoned
   /// takes its index with it.
   ///
   /// One block at a time: a chain builds or validates one block at a time.
   class EventIndexer
   {
     public:
      using MakeContext = std::function<std::unique_ptr<SystemContext>()>;
      /// `makeContext` is called once, on the indexer's thread
      explicit EventIndexer(MakeContext makeContext);
      ~EventIndexer();
      EventIndexer(const EventIndexer&)            = delete;
      EventIndexer& operator=(const EventIndexer&) = delete;

      // The chain thread. A block is named by the number begin returns;
      // the other calls do nothing for a block that is no longer current.

      /// A block starts on `base`. `events` is its buffer, which stays
      /// where it is and is only appended to until finish or abandon
      /// returns.
      std::uint64_t begin(BlockNum blockNum, ConstRevisionPtr base, const UiEventBlock* events);
      /// A transaction succeeded: the buffer's first `count` events are
      /// the block's from now on.
      void publish(std::uint64_t block, std::uint32_t count);
      /// The block is complete with `count` events. Waits until they are
      /// indexed. Returns the revision that holds the index, or nothing if
      /// the block has no index (it emitted no history event, or the index
      /// could not be written, which is logged).
      ConstRevisionPtr finish(std::uint64_t block, std::uint32_t count);
      /// The block is dropped. Returns once the indexer no longer reads
      /// its buffer.
      void abandon(std::uint64_t block);

      /// The longest the chain thread waits for the indexer in finish or
      /// abandon before the process is stopped with a message that says
      /// which wait it was. None by default. A tester sets it, so that a
      /// mistake in this hand-off fails a test instead of hanging it.
      std::chrono::seconds waitLimit{0};

     private:
      void run();

      MakeContext             makeContext;
      std::mutex              mutex;
      std::condition_variable wake;  // the indexer
      std::condition_variable done;  // the chain thread
      // Waits for the indexer to be done with `block`. Holds `l`.
      void waitDone(std::unique_lock<std::mutex>& l, std::uint64_t block, const char* what);
      // The chain thread drops `block`: the indexer stops reading its
      // buffer, if it ever began. Holds `l`.
      void drop(std::unique_lock<std::mutex>& l, std::uint64_t block, const char* what);

      std::uint64_t           current   = 0;  // the chain's block; 0: none
      std::uint64_t           lastBlock = 0;
      // The block the indexer's thread is on (0: none) and the last one
      // it, or the chain thread in its place, is done with. A block the
      // indexer never took up is done when the chain thread says so.
      std::uint64_t           working   = 0;
      std::uint64_t           completed = 0;
      BlockNum                blockNum  = 0;
      ConstRevisionPtr        base;
      const UiEventBlock*     events    = nullptr;
      std::uint32_t           published = 0;
      bool                    finishing = false;
      bool                    stopping  = false;
      ConstRevisionPtr        result;
      std::thread             thread;
   };
}  // namespace psibase
