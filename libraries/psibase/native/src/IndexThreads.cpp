#include <psibase/IndexThreads.hpp>

#include <psibase/BlockContext.hpp>
#include <psibase/CpuAccounting.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/check.hpp>
#include <psibase/log.hpp>
#include <psio/key.hpp>
#include <psio/pssz.hpp>

#include <algorithm>
#include <chrono>
#include <limits>
#include <map>
#include <new>
#include <stdexcept>

namespace psibase
{
   void FailedBits::load(std::span<const std::uint64_t> words)
   {
      for (std::size_t i = 0; i < numWords; ++i)
         bits[i].store(i < words.size() ? words[i] : 0, std::memory_order_relaxed);
   }

   std::vector<std::uint64_t> FailedBits::words(std::uint32_t count) const
   {
      std::vector<std::uint64_t> result((std::size_t{count} + 63) / 64);
      for (std::size_t i = 0; i < result.size() && i < numWords; ++i)
         result[i] = bits[i].load(std::memory_order_relaxed);
      return result;
   }

   bool isNodeFailure(const std::exception_ptr& error, const Database& db)
   {
      return db.storeFailed() || isNodeFailure(error);
   }

   bool isNodeFailure(const std::exception_ptr& error)
   {
      try
      {
         std::rethrow_exception(error);
      }
      catch (const StoreFailure&)
      {
         return true;
      }
      catch (const EngineFailure&)
      {
         return true;
      }
      catch (const TimeoutException&)
      {
         return true;
      }
      catch (const accounting::Cancelled&)
      {
         return true;
      }
      catch (const TransactionDeferred&)
      {
         return true;
      }
      catch (const std::bad_alloc&)
      {
         return true;
      }
      catch (...)
      {
         return false;
      }
   }

   namespace
   {
      using Clock = std::chrono::steady_clock;

      std::uint64_t nanoseconds(Clock::duration d)
      {
         return static_cast<std::uint64_t>(
             std::chrono::duration_cast<std::chrono::nanoseconds>(d).count());
      }

      std::string textOf(const std::exception_ptr& error)
      {
         try
         {
            std::rethrow_exception(error);
         }
         catch (const std::exception& e)
         {
            return e.what();
         }
         catch (...)
         {
            return "an exception that is no std::exception";
         }
      }

      // The first row of the table of failed events of `db`, if it is
      // erased for a block of time `now`: its key. The table is in block
      // order, so an erased row is always before every row that is not.
      std::optional<std::vector<char>> firstErased(Database& database, DbId db, BlockTime now)
      {
         const auto prefix = psio::to_key(failedIndexEventPrefix());
         auto       found  = database.kvGreaterEqualRaw(db, prefix, prefix.size());
         if (!found)
            return std::nullopt;
         FailedIndexEventRow row;
         try
         {
            row = psio::from_pssz<FailedIndexEventRow>(found->value);
         }
         catch (...)
         {
            return std::nullopt;
         }
         if (!row.isErased(now))
            return std::nullopt;
         return std::vector<char>(found->key.begin(), found->key.end());
      }

      // The row of an index request that was not indexed, in the table of
      // failed events of the database it was for (FailedIndexEventRow). In
      // a database transaction of its own: the event's is gone.
      void logFailed(BlockContext&       block,
                     const WriterPtr&    writer,
                     DbId                db,
                     BlockNum            blockNum,
                     BlockTime           time,
                     const IndexRequest& request)
      {
         FailedIndexEventRow row{.blockNum  = blockNum,
                                 .blockTime = time,
                                 .eventNum  = request.eventNum,
                                 .service   = request.service,
                                 .emitter   = request.emitter,
                                 .key       = request.key,
                                 .value     = request.value,
                                 .gas       = request.gas};
         auto                session = block.db.startWrite(writer);
         block.db.kvPut(db, row.rowKey(), row);
         session.commit();
      }

      // The block's removals from the table of failed events of `db`
      // (consensus: every node makes the same ones, and they are writes
      // of the block like any other). After the block's last event and
      // the end of the block: rows that are erased for the block's time
      // `now` are removed in key order from the start of the table, at
      // most failedIndexEventRemovals and
      // failedIndexEventRemovalsPerFailure more for each row the block
      // added to this table (`added`). What is left over waits for a
      // later block; no read returns an erased row in the meantime.
      // Whether it wrote.
      bool removeErased(BlockContext&    block,
                        const WriterPtr& writer,
                        DbId             db,
                        BlockTime        now,
                        std::uint64_t    added)
      {
         if (!firstErased(block.db, db, now))
            return false;
         const auto limit = failedIndexEventRemovals + failedIndexEventRemovalsPerFailure * added;
         auto       session = block.db.startWrite(writer);
         for (std::uint64_t i = 0; i < limit; ++i)
         {
            auto key = firstErased(block.db, db, now);
            if (!key)
               break;
            block.db.kvRemoveRaw(db, *key);
         }
         session.commit();
         return true;
      }

      // One execution of an index service: its instance, kept from the
      // service's first event of a block to the block's end or to an event
      // of the service that fails.
      struct Running
      {
         Running(BlockContext& block, DbMode mode) : context{block, transaction, trace, mode} {}
         SignedTransaction  transaction;
         TransactionTrace   trace;
         TransactionContext context;
      };
   }  // namespace

   bool hasErasedIndexEvents(Database& database, std::uint32_t thread, BlockTime now)
   {
      return firstErased(database, eventsDb(thread), now).has_value();
   }

   IndexPartition::IndexPartition(ContextFactory make) : make{std::move(make)} {}
   IndexPartition::~IndexPartition() = default;

   IndexPartition::Context& IndexPartition::context(bool metered)
   {
      auto& slot = contexts[metered ? 1 : 0];
      if (!slot)
      {
         Context made;
         made.system = make(metered);
         check(made.system != nullptr, "an index thread has no system context");
         if (metered)
            check(made.system->wasmCache.isMetered(),
                  "an index thread that counts gas needs a metered module cache");
         else
            check(!made.system->wasmCache.isMetered(),
                  "the index thread of the services that cannot fail counts no gas: its module "
                  "cache is not a metered one");
         made.writer = made.system->sharedDatabase.createWriter();
         made.owned  = made.system->sharedDatabase.createOwnedWriter();
         slot        = std::move(made);
      }
      return *slot;
   }

   IndexResult IndexPartition::runRequests(std::uint32_t                 thread,
                                           IndexBlock&                   shared,
                                           std::span<const IndexRequest> requests)
   {
      IndexResult out;
      out.thread = thread;
      try
      {
         check(thread >= 1 && thread < numIndexThreads, "not a thread of index requests");
         // The chain thread lets only a service that cannot fail be
         // indexed on this thread, and on no other.
         const bool cannotFail = thread == cannotFailIndexThread;
         auto&      ctx        = context(!cannotFail);
         const DbId db         = eventsDb(thread);
         BlockContext block{*ctx.system, shared.base, ctx.writer, true};
         // The time a read is made at: it decides which rows of the table
         // of failed events are erased.
         block.current.header.time = shared.time;
         block.indexRootService    = shared.rootService;
         // Sequence numbers (getSequence) carry the time of the block being
         // indexed, set above, and count from 0 for this thread: this
         // context is the thread's for the block and for nothing else.
         block.sequenceCount = 0;
         block.db.setOwnedWriter(db, ctx.owned);
         // Every write to the thread's database that is kept is also a
         // record for the block's state delta (a failed event's are cut
         // with its session).
         block.db.logWrites(true);
         bool wrote = false;
         // Rows this block added to the table of failed events here
         std::uint64_t rowsAdded = 0;
         // The block's instances: one execution of each index service,
         // made at the service's first event of the block and kept to the
         // block's end. See "Instances" in INDEX-THREADS.md.
         std::map<AccountNumber, std::unique_ptr<Running>> running;
         auto instanceOf = [&](AccountNumber service) -> Running&
         {
            auto pos = running.find(service);
            if (pos == running.end())
            {
               ++out.instances;
               pos = running
                         .emplace(service, std::make_unique<Running>(
                                               block, DbMode::index(static_cast<std::uint8_t>(thread))))
                         .first;
            }
            return *pos->second;
         };
         // One call into an index service: `action` in the service's
         // instance of the block, in a database transaction of its own,
         // which is kept if the call returns and gone with everything the
         // call wrote if it does not. `error`: what it failed with, when
         // the failure is the code's own (the same on every node). What
         // the call reported is then taken back, and the instance goes:
         // what the call did to its memory cannot be undone, so the
         // service's next call begins with a new one, on every node
         // alike. The node's own failure is thrown: the thread cannot go
         // on.
         struct Called
         {
            std::exception_ptr error;
            // Gas the call used
            std::uint64_t used = 0;
         };
         auto call = [&](AccountNumber service,
                         std::uint64_t gas,
                         const Action& action,
                         bool          storeFails,
                         bool          engineFails) -> Called
         {
            const auto rootBefore = block.indexRoot;
            // The sequence numbers a failed call took are given again
            const auto sequenceBefore = block.sequenceCount;
            Running&   run        = instanceOf(service);
            Called     result;
            try
            {
               auto session = block.db.startWrite(ctx.writer);
               if (storeFails)
                  block.db.failNextStoreCall();
               if (engineFails)
                  run.context.engineFailsNext = true;
               run.context.execAgain(gas, action);
               session.commit();
            }
            catch (...)
            {
               result.error = std::current_exception();
            }
            // (a test's failure is this call's or nobody's)
            if (storeFails)
               block.db.failNextStoreCall(false);
            result.used = gas - std::min(run.context.fuel.value_or(gas), gas);
            if (result.error)
            {
               if (isNodeFailure(result.error, block.db))
                  std::rethrow_exception(result.error);
               running.erase(service);
               block.indexRoot     = rootBefore;
               block.sequenceCount = sequenceBefore;
            }
            return result;
         };
         for (const IndexRequest& request : requests)
         {
            ++out.events;
            // What the block says of the event, on a node that follows
            const bool marked = !shared.producing && shared.failed.test(request.eventNum);
            if (marked && cannotFail && !out.invalid)
               out.invalid = "the block's record of failed events marks event " +
                             std::to_string(request.eventNum) + " of " + request.service.str() +
                             ", which cannot fail";
            block.indexCannotFail = cannotFail;
            const auto began      = Clock::now();
            // The event's gas: what its emitter stated, the same on every
            // node. A service that cannot fail has none.
            const std::uint64_t gas =
                cannotFail ? std::numeric_limits<std::uint64_t>::max() : request.gas;
            const auto [error, used] =
                call(request.service, gas,
                     indexAction(request.service, IndexArgs{.emitter   = request.emitter,
                                                            .key       = request.key,
                                                            .value     = request.value,
                                                            .eventNum  = request.eventNum,
                                                            .gas       = request.gas,
                                                            .blockNum  = shared.blockNum,
                                                            .blockTime = shared.time}),
                     shared.storageFailsAt == request.eventNum,
                     shared.engineFailsAt == request.eventNum);
            out.gasUsed += used;
            out.samples.push_back({.thread    = thread,
                                   .service   = request.service,
                                   .eventNum  = request.eventNum,
                                   .gasStated = request.gas,
                                   .gasUsed   = used,
                                   .ns        = nanoseconds(Clock::now() - began),
                                   .failed    = error != nullptr});
            if (!error)
            {
               wrote = true;
               if (marked && !out.invalid)
                  out.invalid = "the block's record of failed events marks event " +
                                std::to_string(request.eventNum) + " and index service " +
                                request.service.str() + " indexed it here";
               continue;
            }
            const auto why = textOf(error);
            ++out.failed;
            if (cannotFail)
            {
               PSIBASE_LOG(loggers::generic::get(), error)
                   << "Block " << shared.blockNum << ": index service " << request.service.str()
                   << " cannot fail and failed on event " << request.eventNum << ": " << why;
               continue;
            }
            // An event fails by what it does (an abort, a trap, its gas),
            // so on every node. Where the block is produced the bit says
            // so; a node that follows holds the block to it.
            PSIBASE_LOG(loggers::generic::get(), debug)
                << "Block " << shared.blockNum << ": event " << request.eventNum
                << " failed in index service " << request.service.str() << ": " << why;
            if (shared.producing)
               shared.failed.set(request.eventNum);
            else if (!marked && !out.invalid)
               out.invalid = "event " + std::to_string(request.eventNum) +
                             " of the block is not in its record of failed events and failed in "
                             "index service " +
                             request.service.str() + " here: " + why;
            logFailed(block, ctx.writer, db, shared.blockNum, shared.time, request);
            ++rowsAdded;
            wrote = true;
         }
         // The end of the block for the chain's root service: after the
         // thread's last event, in every block, whether or not the block
         // had an event for it. Not an event: it has no number, counts
         // against no limit, is in no record, and no gas is counted. What
         // it writes is kept if it returns; if it does not (a trap, an
         // abort: the same on every node), its writes are undone, the
         // root is what the service last reported before it in this
         // block, and the node says so.
         if (cannotFail && shared.rootService)
         {
            const auto service    = *shared.rootService;
            block.indexCannotFail = true;
            const auto ended =
                call(service, std::numeric_limits<std::uint64_t>::max(),
                     endBlockAction(service, EndBlockArgs{.blockNum  = shared.blockNum,
                                                          .blockTime = shared.time}),
                     false, false);
            if (!ended.error)
               wrote = true;
            else
               PSIBASE_LOG(loggers::generic::get(), error)
                   << "Block " << shared.blockNum
                   << ": the end of the block failed in root service " << service.str() << ": "
                   << textOf(ended.error);
         }
         // The block's instances end with the block.
         running.clear();
         out.root = block.indexRoot;
         wrote |= removeErased(block, ctx.writer, db, shared.time, rowsAdded);
         if (wrote)
            out.revision = block.db.getModifiedRevision();
         out.log = block.db.takeWritten();
      }
      catch (...)
      {
         // Not an event's failure: the thread itself could not work (no
         // storage session, no context, the store or the engine failed).
         // The block is not valid here, because its index would not be
         // every node's.
         out.invalid = "index thread " + std::to_string(thread) +
                       " could not run: " + textOf(std::current_exception());
      }
      return out;
   }

   std::vector<IndexSample> IndexPartition::trial(
       ConstRevisionPtr                                            base,
       BlockNum                                                    blockNum,
       BlockTime                                                   time,
       std::span<const std::pair<std::uint32_t, IndexRequest>> requests)
   {
      IndexBlock shared;
      // (as the node that produces a block would: IndexBlock's `producing`.
      // The end of a block is no part of a transaction's trial.)
      shared.blockNum = blockNum;
      shared.time     = time;
      shared.base     = std::move(base);
      std::vector<IndexSample> samples;
      for (std::uint32_t thread = 1; thread < numIndexThreads; ++thread)
      {
         std::vector<IndexRequest> own;
         for (const auto& [to, request] : requests)
            if (to == thread)
               own.push_back(request);
         if (own.empty())
            continue;
         auto result = runRequests(thread, shared, own);
         if (result.invalid)
            throw std::runtime_error(*result.invalid);
         // (`result.revision`, with everything the events wrote, ends here)
         samples.insert(samples.end(), result.samples.begin(), result.samples.end());
      }
      return samples;
   }
}  // namespace psibase
