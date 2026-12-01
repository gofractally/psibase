#include <psibase/EventIndexer.hpp>

#include <psibase/BlockContext.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/log.hpp>
#include <psio/pssz.hpp>

#include <bit>
#include <cstdio>
#include <cstdlib>

namespace psibase
{
   EventIndexer::EventIndexer(MakeContext makeContext) : makeContext(std::move(makeContext))
   {
      start();
   }

   EventIndexer::EventIndexer(Runner runner) : runner(std::move(runner))
   {
      start();
   }

   void EventIndexer::start()
   {
      thread = std::thread([this] { run(); });
   }

   EventIndexer::~EventIndexer()
   {
      {
         std::lock_guard l{mutex};
         stopping = true;
         wake.notify_all();
         if (hub)
            hub->indexWake();
      }
      thread.join();
   }

   template <typename P>
   void EventIndexer::waitFor(std::unique_lock<std::mutex>& l, const char* what, P&& pred)
   {
      if (waitLimit.count() == 0)
         done.wait(l, pred);
      else if (!done.wait_for(l, waitLimit, pred))
      {
         // A mistake in the hand-off, or an index that takes for ever:
         // said out loud, where it happened, and not waited out
         std::fprintf(stderr,
                      "The history indexer did not answer within %lld s (%s, block %u, "
                      "working on %llu, done with %llu)\n",
                      static_cast<long long>(waitLimit.count()), what, blockNum,
                      static_cast<unsigned long long>(working),
                      static_cast<unsigned long long>(completed));
         std::abort();
      }
   }

   void EventIndexer::waitDone(std::unique_lock<std::mutex>& l,
                               std::uint64_t                 block,
                               const char*                   what)
   {
      waitFor(l, what, [&] { return completed >= block; });
   }

   void EventIndexer::drop(std::unique_lock<std::mutex>& l, std::uint64_t block, const char* what)
   {
      current = 0;
      if (working == block)
      {
         // It is on this block: it lets go of it and says so
         wake.notify_all();
         if (hub)
            hub->indexWake();
         waitDone(l, block, what);
      }
      else
         // It never took the block up, and now never will
         completed = std::max(completed, block);
      if (hub)
         hub->indexStop();
      hub  = nullptr;
      base = nullptr;
   }

   std::uint64_t EventIndexer::begin(BlockNum         num,
                                     ConstRevisionPtr baseRevision,
                                     UiEventHub&      ring,
                                     UiEventBlock&    events)
   {
      std::unique_lock l{mutex};
      // A block that was neither completed nor abandoned is abandoned now
      if (current)
         drop(l, current, "begin");
      current   = ++lastBlock;
      blockNum  = num;
      base      = std::move(baseRevision);
      finishing = false;
      result    = nullptr;
      hub       = &ring;
      end       = 0;
      // From here on the block's history events are written, and the
      // indexer reads from where the ring's tail is now
      ring.indexBegin(events);
      wake.notify_all();
      return current;
   }

   ConstRevisionPtr EventIndexer::finish(std::uint64_t block)
   {
      if (block != current)
         return nullptr;
      const auto       start = std::chrono::steady_clock::now();
      std::unique_lock l{mutex};
      // Everything of the block is published (the caller saw to it)
      end       = hub->ring().published();
      finishing = true;
      wake.notify_all();
      hub->indexWake();
      // The indexer takes the block up if it has not yet, and completes
      // it: the block waits for its index, however long that takes
      waitDone(l, block, "finish");
      const auto waited = static_cast<std::uint64_t>(
          std::chrono::duration_cast<std::chrono::microseconds>(std::chrono::steady_clock::now() -
                                                                start)
              .count());
      auto& c = hub->counters;
      c.indexEndWaits.store(c.indexEndWaits.load(std::memory_order_relaxed) + 1,
                            std::memory_order_relaxed);
      c.indexEndWaitMicros.store(c.indexEndWaitMicros.load(std::memory_order_relaxed) + waited,
                                 std::memory_order_relaxed);
      c.indexedBlocks.store(c.indexedBlocks.load(std::memory_order_relaxed) + 1,
                            std::memory_order_relaxed);
      // What the chain thread waited for this block's readers, in all
      const auto lag  = c.indexLagWaitMicros.load(std::memory_order_relaxed);
      const auto room = c.indexRoomWaitMicros.load(std::memory_order_relaxed);
      const auto disp = c.lagWaitMicros.load(std::memory_order_relaxed);
      PSIBASE_LOG(loggers::generic::get(), debug)
          << "Events of block " << blockNum << ": the chain thread waited " << waited
          << " us for the index at the block's end, " << (lag - said.lag)
          << " us for the indexer between transactions, " << (room - said.room)
          << " us for room in the ring, " << (disp - said.dispatch) << " us for the socket thread";
      said = {lag, room, disp};
      hub->indexStop();
      hub     = nullptr;
      current = 0;
      base    = nullptr;
      return std::move(result);
   }

   void EventIndexer::abandon(std::uint64_t block)
   {
      std::unique_lock l{mutex};
      if (block != current)
         return;
      drop(l, block, "abandon");
   }

   void EventIndexer::registerRegion(char* data, std::uint32_t size)
   {
      std::lock_guard l{mutex};
      check(working != 0 && working == current, "No block is being indexed");
      check(region == nullptr, "The block's region is already registered");
      check(size >= 4096, "The region is too small");
      region   = data;
      capacity = size;
      filled   = 0;
   }

   std::int64_t EventIndexer::waitEvents(const char* data, std::uint32_t consumed)
   {
      for (;;)
      {
         UiEventHub*   ring;
         std::uint64_t upTo;
         bool          last;
         {
            std::lock_guard l{mutex};
            if (stopping || working == 0 || current != working)
               return abandoned;
            // An instance whose memory moved cannot go on
            check(data == region && region != nullptr, "The indexer's region moved");
            check(consumed <= filled, "The indexer read past the block's events");
            ring = hub;
            last = finishing;
            upTo = finishing ? end : ~std::uint64_t{0};
         }
         // (`ring` stays: the chain thread does not let go of the block
         // before this thread has)
         if (consumed == filled && filled != 0 && capacity - filled < 12 + maxUiEventSize)
         {
            // All of it was read and the next event may not fit: the
            // region is filled again from its front
            filled = 0;
            return restart;
         }
         bool       full = false;
         const auto got  = ring->indexRead(region + filled, capacity - filled, upTo, full);
         filled += got;
         if (filled > consumed)
            return filled;
         if (full)
         {
            filled = 0;
            return restart;
         }
         if (last && ring->indexCursor() >= upTo)
            return finished;
         ring->indexWait([&]
                         {
                            std::lock_guard l{mutex};
                            return stopping || current != working || finishing != last;
                         });
      }
   }

   void EventIndexer::releaseRegion()
   {
      std::lock_guard l{mutex};
      region   = nullptr;
      capacity = 0;
      filled   = 0;
   }

   void EventIndexer::setResult(ConstRevisionPtr built)
   {
      std::lock_guard l{mutex};
      if (working != 0 && working == current)
         result = std::move(built);
   }

   void EventIndexer::run()
   {
      std::unique_ptr<SystemContext> systemContext;
      WriterPtr                      writer;
      // This thread's own engine session: the index is written with it,
      // beside the chain's writer and not through its gate.
      std::shared_ptr<storage::owned_writer> owned;
      if (!runner)
      {
         try
         {
            systemContext = makeContext();
            writer        = systemContext->sharedDatabase.createWriter();
            owned         = systemContext->sharedDatabase.createOwnedWriter();
            systemContext->indexerPort = this;
         }
         catch (std::exception& e)
         {
            PSIBASE_LOG(loggers::generic::get(), error)
                << "The history index cannot run: " << e.what();
         }
         bool said = false;
         runner    = [&, said](EventIndexer&, BlockNum num, ConstRevisionPtr rev) mutable
         {
            if (!systemContext)
               return;
            // One call of the indexer for the block, in one database
            // session: nothing of it is in a revision until the chain
            // thread takes it.
            BlockContext context{*systemContext, rev, writer, true};
            context.db.setOwnedWriter(DbId::writeOnly, owned);
            Action act{.service = AccountNumber{"x-index"},
                       .method  = MethodNumber{"run"},
                       .rawData = psio::to_pssz(std::tuple(num))};
            try
            {
               if (context.execIndexerAction(std::move(act)))
                  setResult(context.db.getModifiedRevision());
            }
            catch (std::exception& e)
            {
               // A block is not held up, and never fails, for its index
               if (std::getenv("PSIBASE_INDEXER_DEBUG"))
                  std::fprintf(stderr, "indexer: block %u: %s\n", num, e.what());
               if (!said)
               {
                  said = true;
                  PSIBASE_LOG(loggers::generic::get(), warning)
                      << "History events of block " << num << " are not indexed: " << e.what();
               }
            }
         };
      }

      std::unique_lock l{mutex};
      for (;;)
      {
         wake.wait(l, [&] { return stopping || current > completed; });
         if (stopping)
            return;
         const auto block = current;
         working          = block;
         const auto num   = blockNum;
         const auto rev   = base;
         l.unlock();
         try
         {
            runner(*this, num, rev);
         }
         catch (std::exception& e)
         {
            PSIBASE_LOG(loggers::generic::get(), warning)
                << "History events of block " << num << " are not indexed: " << e.what();
         }
         l.lock();
         // However the call ended, nothing is copied into its memory now
         region   = nullptr;
         capacity = 0;
         filled   = 0;
         // If it ended before the block did (the indexer could not run),
         // nobody reads the ring for this block: the chain thread is not
         // to wait for a reader that is gone
         if (current == block && hub)
            hub->indexStop();
         working   = 0;
         completed = std::max(completed, block);
         done.notify_all();
         if (stopping)
            return;
      }
   }
}  // namespace psibase
