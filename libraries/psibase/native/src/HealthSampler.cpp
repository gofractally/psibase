// The health sampler thread and its sources (gofractally/psibase#2396).
// Node-local: not consensus.

#include <psibase/HealthSampler.hpp>

#include <psibase/log.hpp>

#include <pthread.h>
#include <sys/resource.h>
#include <sys/statvfs.h>
#include <sys/time.h>
#include <stdlib.h>
#include <unistd.h>
#include <algorithm>
#include <cmath>
#include <fstream>
#include <sstream>
#include <string>
#include <system_error>
#include <utility>

#ifdef __APPLE__
#include <libproc.h>
#include <mach/mach.h>
#include <sys/sysctl.h>
#else
#include <sched.h>
#endif

namespace psibase::health
{
   // ---- the counters ----

   Counters::~Counters()
   {
      for (auto* slot : slots_)
         delete slot;
   }

   Counters& Counters::global()
   {
      // Never destroyed: threads may end, and fold their totals in, after
      // the statics of the process have gone.
      static Counters* const counters = new Counters;
      return *counters;
   }

   ThreadSlot* Counters::attach()
   {
      auto*           slot = new ThreadSlot;
      std::lock_guard l{mutex_};
      slots_.push_back(slot);
      return slot;
   }

   void Counters::detach(ThreadSlot* slot)
   {
      {
         std::lock_guard l{mutex_};
         auto            relax = std::memory_order_relaxed;
         retired_.blocksApplied += slot->blocksApplied.load(relax);
         retired_.transactionsApplied += slot->transactionsApplied.load(relax);
         retired_.requests += slot->requests.load(relax);
         retired_.requestTimeUs += slot->requestTimeUs.load(relax);
         retired_.connectionsOpened += slot->connectionsOpened.load(relax);
         retired_.connectionsClosed += slot->connectionsClosed.load(relax);
         retired_.websocketsOpened += slot->websocketsOpened.load(relax);
         retired_.websocketsClosed += slot->websocketsClosed.load(relax);
         retired_.transactionsFailed += slot->transactionsFailed.load(relax);
         retired_.requestsFailed += slot->requestsFailed.load(relax);
         slots_.erase(std::find(slots_.begin(), slots_.end(), slot));
      }
      delete slot;
   }

   std::size_t Counters::threads() const
   {
      std::lock_guard l{mutex_};
      return slots_.size();
   }

   ActivityTotals Counters::activity()
   {
      auto relax = std::memory_order_relaxed;
      auto ended = activity_.window.load(relax);
      activity_.window.store(ended + 1, relax);
      std::lock_guard l{mutex_};
      ActivityTotals  result{.blocks             = retired_.blocksApplied,
                             .transactions       = retired_.transactionsApplied,
                             .transactionsFailed = retired_.transactionsFailed,
                             .requests           = retired_.requests,
                             .requestsFailed     = retired_.requestsFailed};
      for (auto* slot : slots_)
      {
         result.blocks += slot->blocksApplied.load(relax);
         result.transactions += slot->transactionsApplied.load(relax);
         result.transactionsFailed += slot->transactionsFailed.load(relax);
         result.requests += slot->requests.load(relax);
         result.requestsFailed += slot->requestsFailed.load(relax);
         if (slot->activityWindow.load(relax) == ended)
         {
            auto us = slot->slowestUs.load(relax);
            if (us > result.slowestBlockUs || result.slowestBlockNumber == 0)
            {
               result.slowestBlockUs     = us;
               result.slowestBlockNumber = slot->slowestNumber.load(relax);
            }
         }
      }
      return result;
   }

   CounterTotals Counters::sample()
   {
      auto relax = std::memory_order_relaxed;
      auto ended = sampler_.window.load(relax);
      sampler_.window.store(ended + 1, relax);
      CounterTotals result;
      auto&         n = result.node;
      n.hasChain          = chain_.hasChain.load(relax) != 0;
      n.headBlock         = chain_.headBlock.load(relax);
      n.headBlockTime     = chain_.headBlockTime.load(relax);
      n.irreversibleBlock = chain_.irreversibleBlock.load(relax);
      n.peers             = chain_.peers.load(relax);

      std::lock_guard l{mutex_};
      // What ended is read before what began: a connection ends after it
      // began. Relaxed stores of one thread may still become visible out
      // of order (they do on ARM), so the ends seen can be a few more than
      // the beginnings seen while connections come and go: the gauge is
      // then 0, not a number below it.
      std::uint64_t connectionsClosed = retired_.connectionsClosed;
      std::uint64_t websocketsClosed  = retired_.websocketsClosed;
      for (auto* slot : slots_)
      {
         connectionsClosed += slot->connectionsClosed.load(relax);
         websocketsClosed += slot->websocketsClosed.load(relax);
      }
      std::uint64_t connectionsOpened = retired_.connectionsOpened;
      std::uint64_t websocketsOpened  = retired_.websocketsOpened;
      n.blocksApplied                 = retired_.blocksApplied;
      n.transactionsApplied           = retired_.transactionsApplied;
      result.http.requests            = retired_.requests;
      result.http.requestTimeUs       = retired_.requestTimeUs;
      for (auto* slot : slots_)
      {
         connectionsOpened += slot->connectionsOpened.load(relax);
         websocketsOpened += slot->websocketsOpened.load(relax);
         n.blocksApplied += slot->blocksApplied.load(relax);
         n.transactionsApplied += slot->transactionsApplied.load(relax);
         result.http.requests += slot->requests.load(relax);
         result.http.requestTimeUs += slot->requestTimeUs.load(relax);
         // (window 0 is "before the first sample": blocks applied then are
         // in the totals; none of them is this second's worst)
         if (ended != 0 && slot->window.load(relax) == ended)
         {
            auto us = slot->worstUs.load(relax);
            if (us > n.worstBlockUs || n.worstBlockNumber == 0)
            {
               n.worstBlockUs     = us;
               n.worstBlockNumber = slot->worstNumber.load(relax);
            }
            n.largestBlockBytes = std::max(n.largestBlockBytes, slot->largestBytes.load(relax));
         }
      }
      auto open = [](std::uint64_t opened, std::uint64_t closed)
      { return opened > closed ? opened - closed : 0; };
      result.http.connections = open(connectionsOpened, connectionsClosed);
      auto websockets         = open(websocketsOpened, websocketsClosed);
      n.websockets = static_cast<std::uint32_t>(std::min<std::uint64_t>(websockets, 0xffffffffu));
      return result;
   }

   namespace
   {
      // The calling thread's block of the process's counters, given back
      // when the thread ends
      struct ThreadHandle
      {
         ThreadSlot* slot = Counters::global().attach();
         ~ThreadHandle() { Counters::global().detach(slot); }
      };
   }  // namespace

   ThreadSlot& threadSlot()
   {
      thread_local ThreadHandle handle;
      return *handle.slot;
   }

   // ---- the stream's queue ----

   bool StreamQueue::offer(const Frame& data, std::uint64_t nowMs)
   {
      if (bytes_ != 0 || !frames_.empty())
      {
         if (bytes_ + data->size() > maxBytes_ || nowMs - std::min(nowMs, since_) >= maxMs_)
            return false;
      }
      else
         since_ = nowMs;
      bytes_ += data->size();
      frames_.push_back(data);
      return true;
   }

   void StreamQueue::written(std::uint64_t nowMs)
   {
      if (frames_.empty())
         return;
      bytes_ -= frames_.front()->size();
      frames_.erase(frames_.begin());
      since_ = nowMs;
   }

   void StreamQueue::clear()
   {
      frames_.clear();
      bytes_ = 0;
   }

   // ---- the service ----

   std::uint64_t SystemClock::unixMs() const
   {
      return static_cast<std::uint64_t>(std::chrono::duration_cast<std::chrono::milliseconds>(
                                            std::chrono::system_clock::now().time_since_epoch())
                                            .count());
   }

   namespace
   {
      auto& logger()
      {
         return psibase::loggers::generic::get();
      }
   }  // namespace

   struct Service::Sampler
   {
      std::shared_ptr<Shared>            shared;
      // Null: the record is off. (shared->ring, which this thread alone
      // changes.)
      std::shared_ptr<Ring>              ring;
      std::unique_ptr<Sources>           sources;
      std::shared_ptr<Clock>             clock;
      Recorder                           recorder;
      std::vector<std::shared_ptr<Sink>> subscribers;
      // The recorder setting as this thread last applied it, and the
      // number of changes it had seen then
      bool                        enabled;
      std::uint32_t               changes = 0;
      // The record is off and the stream has no subscriber: nothing is
      // sampled until one comes or the recorder is turned on
      bool                        resting = false;
      std::vector<frame::Segment> segments;
      // The first word of each entry of the segments frame last sent
      std::vector<std::uint32_t> segmentWords;
      // Unix second of the segments frame last sent to everyone
      std::uint64_t segmentsSentAt = 0;
      // The last write failed, with these words
      std::optional<std::string> writeError;
      // The clock as last read, and whether it was seen to go back since
      // the last record
      std::uint64_t seenMs;
      bool          clockBack = false;

      // `targetMs`: the first whole second after the service started
      void run(std::uint64_t targetMs)
      {
         while (true)
         {
            // Wait for the second, or for something to do
            bool                               stop;
            std::vector<std::shared_ptr<Sink>> joining;
            {
               std::unique_lock l{shared->mutex};
               while (true)
               {
                  if (shared->stop || shared->poke)
                     break;
                  if (resting)
                  {
                     // Off and nobody listens: nothing is due until
                     // someone asks
                     shared->wake.wait(l);
                     continue;
                  }
                  auto now = clock->unixMs();
                  if (now < seenMs)
                  {
                     // The clock went back: the next record says so, and
                     // is due at the next whole second of the new time
                     clockBack = true;
                     targetMs  = (now / 1000 + 1) * 1000;
                  }
                  seenMs = now;
                  if (now >= targetMs)
                     break;
                  auto wait = std::max(clock->waitFor(targetMs), std::chrono::microseconds(200));
                  shared->wake.wait_for(l, wait);
               }
               shared->poke = false;
               stop         = shared->stop;
               joining      = std::move(shared->joining);
               shared->joining.clear();
            }
            auto started = std::chrono::steady_clock::now();
            // The clock at the start of the turn: what is turned on or
            // woken in this turn is due at the second after it
            auto turnSecondMs = (clock->unixMs() / 1000 + 1) * 1000;
            // The setting, if it was changed
            if (auto seen = shared->changes.load(std::memory_order_relaxed); seen != changes)
            {
               changes     = seen;
               auto wanted = shared->enabled.load(std::memory_order_relaxed);
               if (wanted != enabled)
                  applyEnabled(wanted);
               else if (wanted)
               {
                  // Turned off and on again since this thread looked: the
                  // record that was promised gone is gone
                  applyEnabled(false);
                  applyEnabled(true);
               }
               targetMs = turnSecondMs;
            }
            if (stop)
            {
               // The node is stopping: its HTTP server closes every
               // connection, the stream's among them, with its own code.
               subscribers.clear();
               shared->subscribers.store(0, std::memory_order_relaxed);
               return;
            }
            for (auto& sink : joining)
               join(std::move(sink));
            // With the record off the sampler works only for the stream
            bool rest = !ring && subscribers.empty();
            if (rest && !resting)
               recorder.turnedOff();
            else if (!rest && resting)
               targetMs = turnSecondMs;
            resting = rest;
            if (!resting)
            {
               auto now = clock->unixMs();
               if (now >= targetMs)
               {
                  sample(now / 1000);
                  // (from the second sampled, not from the clock now: a
                  // sample that ran into the next second is followed at
                  // once by that second's)
                  targetMs = (now / 1000 + 1) * 1000;
               }
            }
            auto ns = static_cast<std::uint64_t>(
                std::chrono::duration_cast<std::chrono::nanoseconds>(
                    std::chrono::steady_clock::now() - started)
                    .count());
            // (this thread is the only writer of both)
            shared->busyNs.store(shared->busyNs.load(std::memory_order_relaxed) + ns,
                                 std::memory_order_relaxed);
            if (ns > shared->worstNs.load(std::memory_order_relaxed))
               shared->worstNs.store(ns, std::memory_order_relaxed);
         }
      }

      void setRing(std::shared_ptr<Ring> made)
      {
         ring = made;
         std::lock_guard l{shared->ringMutex};
         shared->ring = std::move(made);
      }

      // The recorder was turned off: the ring goes, file and all. Turned
      // on: a new ring of the configured span.
      void applyEnabled(bool wanted)
      {
         enabled = wanted;
         writeError.reset();
         // The next record says that the record was interrupted
         recorder.turnedOff();
         if (wanted)
         {
            try
            {
               setRing(std::make_shared<Ring>(shared->path, shared->span, clock->unixMs() / 1000));
               PSIBASE_LOG(logger(), info)
                   << "health: recorder turned on: made " << shared->path.string();
            }
            catch (std::exception& e)
            {
               PSIBASE_LOG(logger(), warning)
                   << "health: recorder turned on, but " << shared->path.string()
                   << " could not be made: " << e.what();
            }
         }
         else
         {
            setRing(nullptr);
            try
            {
               Ring::remove(shared->path);
               PSIBASE_LOG(logger(), info)
                   << "health: recorder turned off: " << shared->path.string() << " was removed";
            }
            catch (std::exception& e)
            {
               PSIBASE_LOG(logger(), warning)
                   << "health: recorder turned off, but " << shared->path.string()
                   << " could not be removed: " << e.what();
            }
            sendAll(std::make_shared<const std::vector<char>>(frame::makeNotice(frame::noticeOff)));
         }
      }

      // Hands a frame to every subscriber; one that does not take it is
      // closed and forgotten
      void sendAll(const Frame& data)
      {
         std::erase_if(subscribers,
                       [&](const std::shared_ptr<Sink>& sink)
                       {
                          if (!sink->alive())
                             return true;
                          if (sink->frame(data))
                             return false;
                          sink->close("too slow");
                          return true;
                       });
         shared->subscribers.store(static_cast<std::uint32_t>(subscribers.size()),
                                   std::memory_order_relaxed);
      }

      static Frame make(std::vector<char>&& data)
      {
         return std::make_shared<const std::vector<char>>(std::move(data));
      }

      // A new subscriber: the backfill, the segments, and the notice if
      // there is one to give
      void join(std::shared_ptr<Sink> sink)
      {
         auto                      now = clock->unixMs() / 1000;
         std::vector<std::uint8_t> records;
         // (no ring: an empty backfill)
         if (ring)
         {
            auto span = std::min<std::uint64_t>(frame::backfillSeconds, ring->capacity());
            // The last 300 seconds, the current one included
            auto first = now + 1 > span ? now + 1 - span : 0;
            try
            {
               ring->forEach(first, now + 1, [&](std::span<const std::uint8_t, recordSize> r)
                             { records.insert(records.end(), r.begin(), r.end()); });
            }
            catch (std::exception& e)
            {
               PSIBASE_LOG(logger(), warning)
                   << "health: the ring could not be read: " << e.what();
            }
         }
         bool ok = sink->frame(make(frame::makeBackfill(records)));
         if (ok)
         {
            if (auto nowMs = sources->segments(segments))
               ok = sink->frame(make(frame::makeSegments(now, *nowMs, segments)));
         }
         if (ok && !enabled)
            ok = sink->frame(make(frame::makeNotice(frame::noticeOff)));
         if (ok && writeError)
            ok = sink->frame(
                make(frame::makeNotice(std::string(frame::noticeWriteError) + *writeError)));
         if (ok)
         {
            // (connections that ended while nothing was being sent)
            std::erase_if(subscribers, [](const auto& s) { return !s->alive(); });
            subscribers.push_back(std::move(sink));
            shared->subscribers.store(static_cast<std::uint32_t>(subscribers.size()),
                                      std::memory_order_relaxed);
         }
         else
            sink->close("too slow");
      }

      // One sample: the record into the ring (if the node keeps one) and
      // to the subscribers; the segments if they are due and have changed
      void sample(std::uint64_t time)
      {
         auto s = sources->sample();
         // The stream's own subscribers are WebSockets too (they are not
         // in the node's socket set, which is what the counters count)
         auto websockets   = std::uint64_t{s.node.websockets} + subscribers.size();
         s.node.websockets = static_cast<std::uint32_t>(std::min<std::uint64_t>(websockets, 0xffffffffu));
         auto record = recorder.record(time, s, std::exchange(clockBack, false)).encode();
         try
         {
            if (ring)
               ring->write(record);
            writeError.reset();
         }
         catch (std::system_error& e)
         {
            auto error = frame::systemError(e.code().value());
            // Said once per failure, not once a second
            if (writeError != error)
            {
               PSIBASE_LOG(logger(), warning) << "health: " << shared->path.string()
                                              << " could not be written: " << error;
               sendAll(make(frame::makeNotice(std::string(frame::noticeWriteError) + error)));
               writeError = error;
            }
         }
         shared->records.store(shared->records.load(std::memory_order_relaxed) + 1,
                               std::memory_order_relaxed);
         if (subscribers.empty())
            return;
         sendAll(make(frame::makeRecord(record)));
         if (subscribers.empty() ||
             (time < segmentsSentAt + frame::segmentsEvery && time >= segmentsSentAt))
            return;
         if (auto nowMs = sources->segments(segments))
         {
            // Changed: another number of segments, or another flags and
            // freed word of one. (Ages change every second; they do not
            // count.)
            bool same = segments.size() == segmentWords.size();
            for (std::size_t i = 0; same && i < segments.size(); ++i)
               same = frame::segmentWord(segments[i]) == segmentWords[i];
            if (!same)
            {
               segmentWords.clear();
               for (const auto& segment : segments)
                  segmentWords.push_back(frame::segmentWord(segment));
               segmentsSentAt = time;
               sendAll(make(frame::makeSegments(time, *nowMs, segments)));
            }
         }
      }
   };

   Service::Service(const std::filesystem::path& path,
                    std::uint32_t                span,
                    bool                         enabled,
                    std::unique_ptr<Sources>     sources,
                    std::shared_ptr<Clock>       clock,
                    Ring::OpenResult*            opened)
   {
      auto startedMs = clock->unixMs();
      enabled        = enabled && span != 0;
      shared_        = std::make_shared<Shared>();
      shared_->path  = path;
      shared_->span  = span;
      if (enabled)
         shared_->ring = std::make_shared<Ring>(path, span, startedMs / 1000, opened);
      else if (Ring::remove(path))
         PSIBASE_LOG(logger(), info)
             << "health: the record is off: " << path.string() << " was removed";
      shared_->enabled.store(enabled);
      thread_ = std::thread(
          [shared = shared_, sources = std::move(sources), clock = std::move(clock), enabled,
           startedMs]() mutable
          {
#ifdef __APPLE__
             pthread_setname_np("health");
#else
             pthread_setname_np(pthread_self(), "health");
#endif
             Sampler sampler{.shared  = shared,
                             .ring    = shared->ring,
                             .sources = std::move(sources),
                             .clock   = std::move(clock),
                             .enabled = enabled,
                             .resting = !enabled,
                             .seenMs  = startedMs};
             if (!enabled)
                sampler.recorder.turnedOff();
             sampler.run((startedMs / 1000 + 1) * 1000);
          });
   }

   Service::~Service()
   {
      stop();
   }

   void Service::stop()
   {
      {
         std::lock_guard l{shared_->mutex};
         shared_->stop = true;
      }
      shared_->wake.notify_one();
      if (thread_.joinable())
         thread_.join();
   }

   std::optional<bool> Service::setEnabled(bool enabled)
   {
      if (enabled && shared_->span == 0)
         return std::nullopt;
      bool before = shared_->enabled.exchange(enabled, std::memory_order_relaxed);
      if (before != enabled)
      {
         shared_->changes.fetch_add(1, std::memory_order_relaxed);
         {
            std::lock_guard l{shared_->mutex};
            shared_->poke = true;
         }
         shared_->wake.notify_one();
      }
      return before;
   }

   std::optional<RecorderChange> Service::setRecorder(bool enabled)
   {
      auto before = setEnabled(enabled);
      if (!before)
         return std::nullopt;
      RecorderChange change{.removed = *before && !enabled};
      if (persist_)
      {
         try
         {
            persist_(enabled);
         }
         catch (std::exception& e)
         {
            change.persisted = false;
            PSIBASE_LOG(logger(), warning)
                << "health: the recorder is " << (enabled ? "on" : "off")
                << " until the node stops: the setting could not be written to the config file: "
                << e.what();
         }
      }
      return change;
   }

   std::shared_ptr<Ring> Service::ring() const
   {
      std::lock_guard l{shared_->ringMutex};
      return shared_->ring;
   }

   void Service::subscribe(std::shared_ptr<Sink> sink)
   {
      {
         std::unique_lock l{shared_->mutex};
         // (stopped: the node is going, and its HTTP server closes the
         // connection)
         if (shared_->stop)
            return;
         shared_->joining.push_back(std::move(sink));
         shared_->poke = true;
      }
      shared_->wake.notify_one();
   }

   std::vector<char> Service::range(const RangePlan& plan) const
   {
      if (auto held = ring())
         return psibase::health::range(*held, plan);
      // No ring: no records, every bucket is empty
      return reduce(plan, [](std::uint64_t, std::uint64_t, const EachRecord&) {});
   }

   std::vector<char> infoBody(std::uint32_t              capacity,
                              const storage::store_sizes& sizes,
                              bool                        enabled,
                              std::uint32_t               span)
   {
      auto text = "{\"version\":" + std::to_string(Ring::version) +
                  ",\"recordSize\":" + std::to_string(recordSize) +
                  ",\"capacity\":" + std::to_string(capacity) +
                  ",\"segmentSize\":" + std::to_string(sizes.segment_size) +
                  ",\"compactThreshold\":" + std::to_string(sizes.compact_threshold) +
                  ",\"compactThresholdPinned\":" + std::to_string(sizes.compact_threshold_pinned) +
                  ",\"enabled\":" + (enabled ? "true" : "false") +
                  (span == capacity ? std::string{} : ",\"span\":" + std::to_string(span)) + "}";
      return {text.begin(), text.end()};
   }

   std::optional<std::vector<char>> Service::info() const
   {
      if (!storeSizes_)
         return std::nullopt;
      return infoBody(capacity(), *storeSizes_, enabled(), span());
   }

   ServiceStats Service::stats() const
   {
      auto relax = std::memory_order_relaxed;
      return {.enabled     = shared_->enabled.load(relax),
              .subscribers = shared_->subscribers.load(relax),
              .records     = shared_->records.load(relax),
              .busyNs      = shared_->busyNs.load(relax),
              .worstNs     = shared_->worstNs.load(relax)};
   }

   // ---- the sources of a real node ----

   StoreTotals storeTotalsOf(const storage::health_info& h)
   {
      StoreTotals s;
      s.storeSize = h.store_bytes;
      // (with no limit the store reports the address space it reserved:
      // not a limit)
      s.storeLimit              = h.limit_kind == 0 ? 0 : h.limit_bytes;
      s.limitKind               = h.limit_kind;
      s.cannotGrow              = h.cannot_grow;
      s.compactor               = h.compactor_running;
      s.priorShutdown           = h.prior_shutdown <= 2 ? h.prior_shutdown : 255;
      s.sessions                = h.sessions;
      s.recycledQueue           = h.recycled_queue_depth;
      s.segments                = h.segment_count;
      s.segmentsFree            = h.segments_free;
      s.segmentsActive          = h.segments_active;
      s.segmentsReadOnly        = h.segments_read_only;
      s.segmentsPending         = h.segments_pending;
      s.segmentsQueued          = h.segments_queued;
      s.segmentsPinned          = h.segments_pinned;
      s.segmentsCompactable     = h.segments_compactable;
      s.reclaimable             = h.reclaimable_bytes;
      s.oldestReaderLag         = h.oldest_reader_lag;
      s.compactorHeartbeatAgeMs = h.compactor_heartbeat_age_ms;
      s.controlBlockZones       = h.control_block_zones;
      s.cacheDifficulty         = h.cache_difficulty;
      s.bytesWritten            = h.bytes_written;
      s.compactorBytesCopied    = h.compactor_bytes_copied;
      s.mlockFailures           = h.mlock_failures;
      static_assert(std::tuple_size<decltype(h.operations)>::value == operations);
      s.operationCounts = h.operations;
      return s;
   }

   SystemSources::SystemSources(std::optional<SharedDatabase> database,
                                std::filesystem::path         directory,
                                MemoryFn                      memory,
                                Counters&                     counters)
       : database_(std::move(database)),
         directory_(std::move(directory)),
         memoryFn_(std::move(memory)),
         counters_(counters),
         cpus_(sys::cpus())
   {
   }

   std::optional<std::array<std::uint64_t, 6>> SystemSources::memory()
   {
      using clock = std::chrono::steady_clock;
      // The rule: a measurement is reused until 100 times what it cost has
      // passed since it was made, so measuring takes at most 1% of this
      // thread whatever the size of the store.
      if (measured_ && clock::now() - measured_->at < measured_->cost * memoryReuseFactor)
         return measured_->value;
      if (!memoryFn_)
         return std::nullopt;
      auto start = clock::now();
      auto value = memoryFn_();
      auto end   = clock::now();
      if (!value)
      {
         measured_.reset();
         return std::nullopt;
      }
      measured_ = Measured{.value = value, .at = end, .cost = end - start};
      return value;
   }

   Sample SystemSources::sample()
   {
      Sample s;
      auto   totals    = counters_.sample();
      s.node           = totals.node;
      s.http           = totals.http;
      s.process        = sys::process();
      s.process.memory = memory();
      s.machine        = sys::machine();
      s.machine.volume = sys::volume(directory_);
      s.machine.cpus   = cpus_;
      if (database_)
         s.store = storeTotalsOf(database_->storageHealth());
      return s;
   }

   std::optional<std::uint64_t> SystemSources::segments(std::vector<frame::Segment>& out)
   {
      out.clear();
      if (!database_)
         return std::nullopt;
      auto count = database_->storageHealth().segment_count;
      segmentBuffer_.resize(count);
      auto n = database_->storageHealthSegments(segmentBuffer_.data(), count);
      out.reserve(n);
      for (std::uint32_t i = 0; i < n; ++i)
         out.push_back({.flags  = segmentBuffer_[i].flags,
                        .freed  = segmentBuffer_[i].freed,
                        .vageMs = segmentBuffer_[i].vage});
      return sys::storeClockMs();
   }

   namespace sys
   {
      namespace
      {
         std::uint64_t micros(const timeval& t)
         {
            return static_cast<std::uint64_t>(t.tv_sec) * 1'000'000 +
                   static_cast<std::uint64_t>(t.tv_usec);
         }

#ifdef __APPLE__
         void threadsAndIo(ProcessTotals& p)
         {
            auto          pid = ::getpid();
            proc_taskinfo task;
            if (::proc_pidinfo(pid, PROC_PIDTASKINFO, 0, &task, sizeof(task)) ==
                static_cast<int>(sizeof(task)))
               p.threads = task.pti_threadnum > 0 ? static_cast<std::uint32_t>(task.pti_threadnum) : 0;
            rusage_info_v2 usage;
            if (::proc_pid_rusage(pid, RUSAGE_INFO_V2, reinterpret_cast<rusage_info_t*>(&usage)) == 0)
               p.io = std::pair{std::uint64_t{usage.ri_diskio_bytesread},
                                std::uint64_t{usage.ri_diskio_byteswritten}};
         }

         std::optional<std::pair<std::uint32_t, std::uint32_t>> machineMemory()
         {
            std::uint64_t total = 0;
            std::size_t   size  = sizeof(total);
            if (::sysctlbyname("hw.memsize", &total, &size, nullptr, 0) != 0)
               return std::nullopt;
            vm_statistics64_data_t vm;
            mach_msg_type_number_t count = HOST_VM_INFO64_COUNT;
            if (::host_statistics64(::mach_host_self(), HOST_VM_INFO64,
                                    reinterpret_cast<host_info64_t>(&vm), &count) != KERN_SUCCESS)
               return std::nullopt;
            auto page = static_cast<std::uint64_t>(std::max<long>(::sysconf(_SC_PAGESIZE), 0));
            // "Available": the free and the inactive pages, what the
            // system can hand out without compressing or swapping (the
            // Rust node's definition; a low estimate)
            auto available = (std::uint64_t{vm.free_count} + std::uint64_t{vm.inactive_count}) * page;
            auto mib       = [](std::uint64_t bytes)
            { return static_cast<std::uint32_t>(std::min<std::uint64_t>(bytes >> 20, 0xffffffffu)); };
            return std::pair{mib(total), mib(available)};
         }
#else
         // The number after `name` on its line of a /proc file
         std::optional<std::uint64_t> procField(const std::string& text, std::string_view name)
         {
            std::size_t at = 0;
            while (at < text.size())
            {
               auto end  = text.find('\n', at);
               auto line = std::string_view(text).substr(
                   at, end == std::string::npos ? std::string::npos : end - at);
               if (line.starts_with(name))
               {
                  auto value = line.substr(name.size());
                  while (!value.empty() && (value.front() == ' ' || value.front() == '\t'))
                     value.remove_prefix(1);
                  std::uint64_t result = 0;
                  std::size_t   digits = 0;
                  while (digits < value.size() && value[digits] >= '0' && value[digits] <= '9')
                     result = result * 10 + static_cast<std::uint64_t>(value[digits++] - '0');
                  if (digits == 0)
                     return std::nullopt;
                  return result;
               }
               if (end == std::string::npos)
                  break;
               at = end + 1;
            }
            return std::nullopt;
         }
         std::optional<std::string> readAll(const char* path)
         {
            std::ifstream in(path);
            if (!in)
               return std::nullopt;
            std::stringstream s;
            s << in.rdbuf();
            return s.str();
         }

         void threadsAndIo(ProcessTotals& p)
         {
            // Field 20 of /proc/self/stat, counted from the last ')': the
            // second field is the name and may hold anything
            if (auto stat = readAll("/proc/self/stat"))
            {
               auto paren = stat->rfind(')');
               if (paren != std::string::npos)
               {
                  std::istringstream rest(stat->substr(paren + 1));
                  std::string        field;
                  for (int i = 0; i <= 17 && (rest >> field); ++i)
                     if (i == 17)
                     {
                        try
                        {
                           p.threads = static_cast<std::uint32_t>(std::stoul(field));
                        }
                        catch (...)
                        {
                        }
                     }
               }
            }
            if (auto io = readAll("/proc/self/io"))
            {
               auto read    = procField(*io, "read_bytes:");
               auto written = procField(*io, "write_bytes:");
               if (read && written)
                  p.io = std::pair{*read, *written};
            }
         }

         std::optional<std::pair<std::uint32_t, std::uint32_t>> machineMemory()
         {
            auto meminfo = readAll("/proc/meminfo");
            if (!meminfo)
               return std::nullopt;
            auto total     = procField(*meminfo, "MemTotal:");
            auto available = procField(*meminfo, "MemAvailable:");
            if (!total || !available)
               return std::nullopt;
            auto mib = [](std::uint64_t kb)
            { return static_cast<std::uint32_t>(std::min<std::uint64_t>(kb / 1024, 0xffffffffu)); };
            return std::pair{mib(*total), mib(*available)};
         }
#endif
      }  // namespace

      ProcessTotals process()
      {
         ProcessTotals p;
         rusage        usage = {};
         ::getrusage(RUSAGE_SELF, &usage);
         p.cpuUserUs       = micros(usage.ru_utime);
         p.cpuSystemUs     = micros(usage.ru_stime);
         p.majorPageFaults = usage.ru_majflt > 0 ? static_cast<std::uint64_t>(usage.ru_majflt) : 0;
         threadsAndIo(p);
         return p;
      }

      std::optional<std::pair<std::uint64_t, std::uint64_t>> volume(
          const std::filesystem::path& directory)
      {
         struct statvfs fs;
         if (::statvfs(directory.c_str(), &fs) != 0)
            return std::nullopt;
         auto unit = static_cast<std::uint64_t>(fs.f_frsize);
         return std::pair{static_cast<std::uint64_t>(fs.f_blocks) * unit,
                          static_cast<std::uint64_t>(fs.f_bavail) * unit};
      }

      MachineTotals machine()
      {
         MachineTotals m;
         double        load[1];
         if (::getloadavg(load, 1) == 1)
            m.loadX100 = static_cast<std::uint16_t>(std::clamp(load[0] * 100.0, 0.0, 65535.0));
         m.memoryMib = machineMemory();
         return m;
      }

      std::uint16_t cpus()
      {
         long n = 0;
#ifndef __APPLE__
         cpu_set_t set;
         if (::sched_getaffinity(0, sizeof(set), &set) == 0)
            n = CPU_COUNT(&set);
#endif
         if (n <= 0)
            n = ::sysconf(_SC_NPROCESSORS_ONLN);
         return static_cast<std::uint16_t>(std::clamp<long>(n, 0, 65535));
      }

      std::uint64_t storeClockMs()
      {
         // The store stamps with steady_clock (sal/time.hpp): the machine's
         // monotonic clock
         return static_cast<std::uint64_t>(std::chrono::duration_cast<std::chrono::milliseconds>(
                                               std::chrono::steady_clock::now().time_since_epoch())
                                               .count());
      }
   }  // namespace sys
}  // namespace psibase::health
