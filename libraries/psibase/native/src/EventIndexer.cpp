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
      // What the `events` service is given of one event: who emitted it,
      // which of the service's events it is (the name that begins its
      // data), and its packed arguments.
      struct IndexedEvent
      {
         AccountNumber     service;
         MethodNumber      type;
         std::vector<char> data;
         PSIO_REFLECT(IndexedEvent, service, type, data)
      };

      // The history events among events [from, to) of the buffer that are
      // well formed, in order.
      std::vector<IndexedEvent> collect(const UiEventBlock& events,
                                        std::uint32_t       from,
                                        std::uint32_t       to)
      {
         std::vector<IndexedEvent> result;
         for (auto i = from; i < to; ++i)
         {
            if (events.kind(i) != EventKind::history)
               continue;
            // The service wrote these bytes; nothing has looked at them yet
            auto bytes = events.event(i);
            auto event = psio::validated_pssz_view<UiEvent>(std::span<const char>{bytes});
            if (!event)
            {
               continue;
            }
            auto body = event->body();
            auto data = body->data().unpack();
            // An event that is to be stored names itself: the method
            // number its schema knows it by, in front of its arguments
            if (data.size() < 8)
               continue;
            std::uint64_t name;
            std::memcpy(&name, data.data(), 8);
            result.push_back(IndexedEvent{.service = events.caller(i),
                                          .type    = MethodNumber{name},
                                          .data    = {data.begin() + 8, data.end()}});
         }
         return result;
      }
   }  // namespace

   EventIndexer::EventIndexer(MakeContext makeContext) : makeContext(std::move(makeContext))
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

   void EventIndexer::waitDone(std::unique_lock<std::mutex>& l,
                               std::uint64_t                 block,
                               const char*                   what)
   {
      auto isDone = [&] { return completed >= block; };
      if (waitLimit.count() == 0)
         done.wait(l, isDone);
      else if (!done.wait_for(l, waitLimit, isDone))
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

   void EventIndexer::drop(std::unique_lock<std::mutex>& l, std::uint64_t block, const char* what)
   {
      current = 0;
      if (working == block)
      {
         // It is on this block: it lets go of the buffer and says so
         wake.notify_all();
         waitDone(l, block, what);
      }
      else
         // It never took the block up, and now never will
         completed = std::max(completed, block);
      events = nullptr;
      base   = nullptr;
   }

   std::uint64_t EventIndexer::begin(BlockNum            num,
                                     ConstRevisionPtr    baseRevision,
                                     const UiEventBlock* buffer)
   {
      std::unique_lock l{mutex};
      // A block that was neither completed nor abandoned is abandoned now
      if (current)
         drop(l, current, "begin");
      current   = ++lastBlock;
      blockNum  = num;
      base      = std::move(baseRevision);
      events    = buffer;
      published = 0;
      finishing = false;
      result    = nullptr;
      wake.notify_all();
      return current;
   }

   void EventIndexer::publish(std::uint64_t block, std::uint32_t count)
   {
      std::lock_guard l{mutex};
      if (block != current || count <= published)
         return;
      published = count;
      wake.notify_all();
   }

   ConstRevisionPtr EventIndexer::finish(std::uint64_t block, std::uint32_t count)
   {
      std::unique_lock l{mutex};
      if (block != current)
         return nullptr;
      published = std::max(published, count);
      finishing = true;
      wake.notify_all();
      // The indexer takes the block up if it has not yet, and completes it
      waitDone(l, block, "finish");
      current = 0;
      events  = nullptr;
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

   void EventIndexer::run()
   {
      std::unique_ptr<SystemContext> systemContext;
      WriterPtr                      writer;
      // This thread's own engine session: the index is written with it,
      // beside the chain's writer and not through its gate.
      std::shared_ptr<storage::owned_writer> owned;
      try
      {
         systemContext = makeContext();
         writer        = systemContext->sharedDatabase.createWriter();
         owned         = systemContext->sharedDatabase.createOwnedWriter();
      }
      catch (std::exception& e)
      {
         PSIBASE_LOG(loggers::generic::get(), error)
             << "The history index cannot run: " << e.what();
      }

      // Events of blocks that are part of the chain and whose index could
      // not be written (while a chain boots, the service that stores them
      // is not there yet). They are given again with the next block, under
      // their own numbers, a few times.
      struct Batch
      {
         BlockNum                  blockNum = 0;
         std::uint32_t             first    = 0;
         std::vector<IndexedEvent> events;
         unsigned                  attempts = 0;
      };
      std::vector<Batch> carried;
      constexpr unsigned    maxAttempts = 4;
      constexpr std::size_t maxCarried  = 1 << 16;  // events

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
         const auto buf   = events;
         // This block, from its first event to its last. Everything the
         // indexer writes for it is in `context`'s write session, which is
         // one session for the block: nothing of it is in a revision until
         // the chain thread takes it.
         std::unique_ptr<BlockContext> context;
         std::vector<Batch>            mine;        // this block's events
         std::uint32_t                 taken  = 0;  // events of the buffer looked at
         std::uint32_t                 stored = 0;  // history events seen
         bool                          failed = !systemContext;

         // Called without the lock
         auto deliver = [&](const Batch& batch)
         {
            if (!context)
            {
               context = std::make_unique<BlockContext>(*systemContext, rev, writer, true);
               context->db.setOwnedWriter(DbId::writeOnly, owned);
            }
            Action act{.service = AccountNumber{"events"},
                       .method  = MethodNumber{"deliver"},
                       .rawData = psio::to_pssz(std::tuple(batch.blockNum, batch.first,
                                                           batch.events))};
            context->execIndexerAction(std::move(act));
         };
         auto attempt = [&](auto&& work)
         {
            if (failed)
               return;
            try
            {
               work();
            }
            catch (std::exception& e)
            {
               // A block is not held up, and never fails, for its index.
               // What was written for it is not kept; its events are
               // tried again with the next block.
               PSIBASE_LOG(loggers::generic::get(), warning)
                   << "History events of block " << num << " are not indexed yet: " << e.what();
               failed = true;
               context.reset();
            }
         };
         bool gaveCarried = false;
         auto giveCarried = [&]
         {
            if (gaveCarried)
               return;
            gaveCarried = true;
            for (const auto& batch : carried)
               deliver(batch);
         };

         for (;;)
         {
            wake.wait(l, [&]
                      { return stopping || current != block || finishing || published > taken; });
            if (stopping || current != block)
               break;
            if (published > taken)
            {
               const auto from = taken, to = published;
               l.unlock();
               // The chain thread only appends past `to`, and the buffer
               // does not move: these are read without the lock.
               Batch batch{.blockNum = num, .first = stored};
               try
               {
                  batch.events = collect(*buf, from, to);
               }
               catch (std::exception&)
               {
               }
               if (!batch.events.empty())
               {
                  stored += static_cast<std::uint32_t>(batch.events.size());
                  attempt([&]
                          {
                             giveCarried();
                             deliver(batch);
                             // Into the tree now, while the chain thread goes on
                             context->db.getModifiedRevision();
                          });
                  mine.push_back(std::move(batch));
               }
               l.lock();
               taken = to;
               continue;
            }
            // finishing, and everything published has been taken
            ConstRevisionPtr built;
            l.unlock();
            if (!carried.empty())
               attempt([&] { giveCarried(); });
            if (context && !failed)
               attempt([&] { built = context->db.getModifiedRevision(); });
            context.reset();
            if (failed)
            {
               built = nullptr;
               // The block is part of the chain; its events are kept for
               // the next
               for (auto& batch : carried)
                  ++batch.attempts;
               std::erase_if(carried, [&](const Batch& b) { return b.attempts >= maxAttempts; });
               for (auto& batch : mine)
                  carried.push_back(std::move(batch));
               std::size_t total = 0;
               for (const auto& batch : carried)
                  total += batch.events.size();
               while (total > maxCarried && !carried.empty())
               {
                  total -= carried.front().events.size();
                  carried.erase(carried.begin());
               }
            }
            else
               carried.clear();
            l.lock();
            if (current == block)
               result = std::move(built);
            break;
         }
         if (context)
         {
            l.unlock();
            context.reset();
            l.lock();
         }
         working   = 0;
         completed = std::max(completed, block);
         done.notify_all();
         if (stopping)
            return;
      }
   }
}  // namespace psibase
