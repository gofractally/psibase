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
   namespace
   {
      constexpr std::uint32_t recordHeader = 12;  // u32 size, u64 service
   }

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
         waitDone(l, block, what);
      }
      else
         // It never took the block up, and now never will
         completed = std::max(completed, block);
      regionState.store(regionNone);
      base = nullptr;
   }

   std::uint64_t EventIndexer::begin(BlockNum num, ConstRevisionPtr baseRevision)
   {
      std::unique_lock l{mutex};
      // A block that was neither completed nor abandoned is abandoned now
      if (current)
         drop(l, current, "begin");
      current      = ++lastBlock;
      blockNum     = num;
      base         = std::move(baseRevision);
      finishing    = false;
      result       = nullptr;
      region       = nullptr;
      capacity     = 0;
      committed    = 0;
      epoch        = 0;
      wantRoom     = false;
      parked       = false;
      written      = 0;
      shifted      = 0;
      committedOwn = 0;
      spill.clear();
      regionState.store(regionPending);
      wake.notify_all();
      return current;
   }

   void EventIndexer::write(std::uint64_t block, AccountNumber service, std::span<const char> event)
   {
      if (block != current)
         return;
      if (regionState.load() == regionNone)
         return;
      std::unique_lock l{mutex};
      // The indexer registers its region when it takes the block up
      if (regionState.load() == regionPending)
         waitFor(l, "region", [&] { return regionState.load() != regionPending; });
      if (regionState.load() != regionReady)
         return;
      const auto need = recordHeader + static_cast<std::uint32_t>(event.size());
      auto       put  = [&](char* to)
      {
         const auto size = static_cast<std::uint32_t>(event.size());
         std::memcpy(to, &size, 4);
         std::memcpy(to + 4, &service.value, 8);
         std::memcpy(to + recordHeader, event.data(), event.size());
      };
      if (!spill.empty() || (written + need > capacity && (written - committedOwn) + need > capacity))
      {
         // The transaction has emitted more than the whole region holds.
         // What is not the block's yet cannot be given to the indexer and
         // cannot be dropped: the rest of the transaction's events wait
         // here, on the node's side, and are given in parts once it has
         // succeeded (publish). Rare, and the one case with a second copy.
         if (spill.empty())
            spillBase = shifted + written;
         const auto at = spill.size();
         spill.resize(at + need);
         put(spill.data() + at);
         return;
      }
      if (written + need > capacity && !makeRoom(l))
         return;
      put(region + written);
      written += need;
   }

   bool EventIndexer::makeRoom(std::unique_lock<std::mutex>& l)
   {
      // Back-pressure inside the block: the indexer reads what is the
      // block's, then what is not yet moves to the front
      wantRoom = true;
      wake.notify_all();
      waitFor(l, "room", [&] { return parked || regionState.load() != regionReady; });
      wantRoom = false;
      if (regionState.load() != regionReady)
         return false;
      std::memmove(region, region + committed, written - committed);
      written -= committed;
      shifted += committed;
      committedOwn = 0;
      committed    = 0;
      parked       = false;
      ++epoch;
      wake.notify_all();
      return true;
   }

   void EventIndexer::drainSpill(std::unique_lock<std::mutex>& l)
   {
      // The transaction succeeded: its events that did not fit are the
      // block's, and go through the region a part at a time
      std::size_t at = 0;
      while (at < spill.size() && regionState.load() == regionReady)
      {
         std::uint32_t size;
         std::memcpy(&size, spill.data() + at, 4);
         const auto need = recordHeader + size;
         if (written + need > capacity)
         {
            committed    = written;
            committedOwn = written;
            if (!makeRoom(l))
               break;
            continue;
         }
         std::memcpy(region + written, spill.data() + at, need);
         written += need;
         at += need;
      }
      spill.clear();
      committed    = written;
      committedOwn = written;
      wake.notify_all();
   }

   void EventIndexer::rollback(std::uint64_t block, std::uint64_t position)
   {
      if (block != current)
         return;
      if (!spill.empty())
      {
         if (position > spillBase)
         {
            spill.resize(std::min<std::size_t>(spill.size(), position - spillBase));
            return;
         }
         spill.clear();
      }
      // Never behind what the indexer may already have read
      const auto to = position > shifted ? position - shifted : 0;
      if (to < written)
         written = std::max<std::uint32_t>(static_cast<std::uint32_t>(to), committedOwn);
   }

   void EventIndexer::publish(std::uint64_t block)
   {
      // Only if the transaction emitted
      if (block != current || (written == committedOwn && spill.empty()))
         return;
      std::unique_lock l{mutex};
      committed    = written;
      committedOwn = written;
      wake.notify_all();
      if (!spill.empty())
         drainSpill(l);
   }

   ConstRevisionPtr EventIndexer::finish(std::uint64_t block)
   {
      if (block != current)
         return nullptr;
      std::unique_lock l{mutex};
      committed    = written;
      committedOwn = written;
      if (!spill.empty())
         drainSpill(l);
      finishing    = true;
      wake.notify_all();
      // The indexer takes the block up if it has not yet, and completes it
      waitDone(l, block, "finish");
      current = 0;
      base    = nullptr;
      regionState.store(regionNone);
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
      check(regionState.load() == regionPending, "The block's region is already registered");
      check(size >= 4096, "The region is too small");
      region   = data;
      capacity = size;
      regionState.store(regionReady);
      done.notify_all();
   }

   std::int64_t EventIndexer::waitEvents(const char* data, std::uint32_t consumed)
   {
      std::unique_lock l{mutex};
      for (;;)
      {
         if (stopping || working == 0 || current != working)
            return abandoned;
         // The chain thread writes where the region was registered: an
         // instance whose memory moved cannot go on
         check(data == region, "The indexer's region moved");
         check(consumed <= committed, "The indexer read past the block's events");
         if (committed > consumed)
            return committed;
         if (finishing)
            return finished;
         if (wantRoom)
         {
            // Everything of the block has been read: the chain thread
            // moves the rest to the front
            parked           = true;
            const auto moved = epoch;
            done.notify_all();
            wake.wait(l, [&]
                      { return stopping || current != working || epoch != moved || !wantRoom; });
            if (epoch != moved)
               return restart;
            continue;
         }
         wake.wait(l, [&]
                   {
                      return stopping || current != working || committed > consumed ||
                             finishing || wantRoom;
                   });
      }
   }

   void EventIndexer::releaseRegion()
   {
      std::lock_guard l{mutex};
      region   = nullptr;
      capacity = 0;
      if (regionState.load() != regionNone)
         regionState.store(regionNone);
      // The chain thread may be waiting for the region or for room
      done.notify_all();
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
         // However the call ended, nothing is written into its memory now
         region   = nullptr;
         capacity = 0;
         if (current == block)
            regionState.store(regionNone);
         working   = 0;
         completed = std::max(completed, block);
         done.notify_all();
         if (stopping)
            return;
      }
   }
}  // namespace psibase
