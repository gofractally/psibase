#pragma once

// The health sampler (gofractally/psibase#2396): one thread that, once a
// second on the second, gathers the node's figures, writes a record into the
// ring file and gives it to the stream's subscribers. The format and the
// rules are doc/node-files/health-ring.md; the Rust node's is
// rust/node/psinode-native/src/health/sampler.rs.
//
// What it may not do: nothing here runs on the chain's thread or on a
// request's thread but Service::subscribe, setEnabled, enabled and range.
// subscribe and setEnabled are a push onto a list under a mutex that the
// sampler holds only to take the list (never while it gathers, writes or
// sends), or the store of an atomic; range reads the ring file with
// positioned reads on the caller's thread, having copied the pointer to
// the ring under a mutex that the sampler takes only when the ring is made
// or removed. The sampler never waits for a subscriber: a frame is handed to the
// subscriber's sink, which takes it or says it is too far behind, and then
// the subscriber is closed.
//
// Time: the sampler sleeps until the system clock shows the next whole
// second and takes its sample then. The record's time is that second: the
// record of second t is taken at the start of t, and its "in this second"
// figures are what happened since the previous record. A sampler that wakes
// late skips the seconds it missed: their slots stay as they were, and the
// next record's differences cover the whole gap.
//
// Off (gofractally/psibase#2400): the record is off when the node's span is
// 0 (`health-span`) or the recorder was turned off. Off means no file: the
// ring is removed and the service holds none. The stream still works: while
// it has a subscriber the sampler takes its sample each second and sends
// the record, which is written nowhere. With the record off and no
// subscriber the sampler rests: nothing is sampled.

#include <psibase/HealthCounters.hpp>
#include <psibase/HealthReduce.hpp>
#include <psibase/HealthRing.hpp>
#include <psibase/HealthSample.hpp>
#include <psibase/db.hpp>

#include <atomic>
#include <chrono>
#include <condition_variable>
#include <functional>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <thread>
#include <vector>

namespace psibase::health
{
   // Where the sampler gets its figures. Called on the sampler thread only.
   struct Sources
   {
      virtual ~Sources() = default;
      virtual Sample sample() = 0;
      // The store's segments into `out` (cleared first), and the store's
      // clock now in milliseconds (what a segment's age stamp is measured
      // against). Empty: not available.
      virtual std::optional<std::uint64_t> segments(std::vector<frame::Segment>& out) = 0;
   };

   // The sampler's clock
   struct Clock
   {
      virtual ~Clock() = default;
      // The system clock: milliseconds since the Unix epoch
      virtual std::uint64_t unixMs() const = 0;
      // How long the sampler may sleep before it looks at the clock again
      // when it waits for `targetMs` (a test's clock answers 0 and moves
      // itself)
      virtual std::chrono::microseconds waitFor(std::uint64_t targetMs) const
      {
         auto now = unixMs();
         return std::chrono::milliseconds(targetMs > now ? targetMs - now : 0);
      }
   };
   struct SystemClock : Clock
   {
      std::uint64_t unixMs() const override;
   };

   using Frame = std::shared_ptr<const std::vector<char>>;

   // A subscriber of the stream as the sampler sees it. The sampler calls
   // it on its own thread; an implementation queues the frame for its
   // connection and returns at once.
   struct Sink
   {
      virtual ~Sink() = default;
      // Takes a frame. false: the subscriber is too far behind (or gone);
      // the sampler closes it and forgets it.
      virtual bool frame(const Frame& data) = 0;
      // Closes the connection; what waits to be written is dropped
      virtual void close(const char* reason) = 0;
      // The connection is still there
      virtual bool alive() const = 0;
   };

   // The queue of one subscriber of the stream, and the rule for a client
   // that does not keep up (doc/node-files/health-ring.md, "The stream"):
   // when frames already wait in the queue and nothing has been written to
   // the connection for `maxMs`, or the frames waiting and the new one are
   // more than `maxBytes`, the frame is refused. The caller then drops what
   // waits and closes the connection (1008, "too slow"). Not synchronized:
   // its owner holds a lock around every call.
   class StreamQueue
   {
     public:
      // The most bytes of frames a subscriber may have been given and not
      // written yet (the backfill is 115 kB; the segments of a store of a
      // terabyte, 262 kB)
      static constexpr std::size_t defaultMaxBytes = 4 * 1024 * 1024;
      // How long a subscriber may go without anything being written to it
      // while frames wait
      static constexpr std::uint64_t defaultMaxMs = 5000;

      explicit StreamQueue(std::size_t maxBytes = defaultMaxBytes, std::uint64_t maxMs = defaultMaxMs)
          : maxBytes_(maxBytes), maxMs_(maxMs)
      {
      }
      // Queues `data` at `nowMs` of a monotonic clock, or refuses it
      bool offer(const Frame& data, std::uint64_t nowMs);
      // The frame to write next (it stays in the queue until `written`);
      // null when nothing waits
      Frame front() const { return frames_.empty() ? nullptr : frames_.front(); }
      // The front frame was written to the connection at `nowMs`
      void written(std::uint64_t nowMs);
      // Drops everything that waits
      void        clear();
      std::size_t bytes() const { return bytes_; }
      std::size_t size() const { return frames_.size(); }

     private:
      std::vector<Frame> frames_;
      std::size_t        bytes_ = 0;
      // When something was last written, or when the first frame was
      // queued onto an empty queue
      std::uint64_t since_ = 0;
      std::size_t   maxBytes_;
      std::uint64_t maxMs_;
   };

   // How the service did, for the node's log and for tests
   struct ServiceStats
   {
      bool          enabled     = false;
      std::uint32_t subscribers = 0;
      std::uint64_t records     = 0;
      // Nanoseconds the sampler spent working (not sleeping) in total, and
      // in its longest turn
      std::uint64_t busyNs  = 0;
      std::uint64_t worstNs = 0;
   };

   // The answer of `GET /native/admin/health/info`: the constants of the
   // format and the store's sizes that a reader of the records needs (the
   // admin page's health view draws segments against them). These members
   // in this order, no spaces, every number a JSON number (all are far
   // below 2^53); the Rust node writes the same bytes
   // (psinode_native::health::info::body). The example is
   // doc/node-files/vectors/health/info.json.
   //
   // `capacity`: the records the ring holds, 0 when the node holds no
   // ring. `span`: the configured span (`health-span`), which is the
   // capacity of the ring whenever there is one; it is a member of its
   // own, the last, only when it is not the capacity: the recorder was
   // turned off on a node with a span, and `span` is the ring that turning
   // it on would make.
   std::vector<char> infoBody(std::uint32_t              capacity,
                              const storage::store_sizes& sizes,
                              bool                        enabled,
                              std::uint32_t               span);

   // What a change of the recorder's setting did
   struct RecorderChange
   {
      // The recorder was on and is off: the record (the ring file) is
      // removed
      bool removed = false;
      // The setting is where the node reads it at its next start. false:
      // it could not be written and holds until the node stops.
      bool persisted = true;
   };

   // The running health service: the sampler thread and the way to it.
   class Service
   {
     public:
      // Why the recorder cannot be turned on
      static constexpr std::string_view spanIsZero =
          "health-span is 0: this node keeps no health record";

      // Starts the sampler thread.
      //
      // `span`: the record's length in seconds (`health-span`), which is
      // the ring's capacity; 0 is "no record". `enabled`: the recorder's
      // setting (`health-recorder`). With a span and the recorder on, the
      // ring file `path` is opened, made, or made anew with another
      // capacity (Ring's constructor), and `opened` says what was found.
      // Otherwise the file is removed if it is there (and what a resize
      // left beside it), the service holds no ring and `opened` is left as
      // it was: the thread then samples only while the stream has a
      // subscriber. Throws std::system_error if the file cannot be opened,
      // made or removed.
      Service(const std::filesystem::path& path,
              std::uint32_t                span,
              bool                         enabled,
              std::unique_ptr<Sources>     sources,
              std::shared_ptr<Clock>       clock,
              Ring::OpenResult*            opened = nullptr);
      // Stops the sampler thread and waits for it
      ~Service();
      Service(const Service&)            = delete;
      Service& operator=(const Service&) = delete;

      // The recorder setting: whether the node keeps the record. Never
      // true with a span of 0.
      bool enabled() const { return shared_->enabled.load(std::memory_order_relaxed); }
      // The configured span, seconds
      std::uint32_t span() const { return shared_->span; }
      // Turns the recorder on or off; the result is what the setting was
      // before. Off: the sampler thread removes the ring file. On: it
      // makes a new, empty ring of the configured span. The caller does
      // not wait for either. No result (see spanIsZero): on was asked for
      // and the span is 0; nothing changes.
      std::optional<bool> setEnabled(bool enabled);
      // What writes the recorder's setting where the node reads it at its
      // next start (the config file's `health-recorder`); it throws when
      // it cannot. Set once by the node, before anything asks.
      void setPersist(std::function<void(bool)> persist) { persist_ = std::move(persist); }
      // setEnabled, and the setting written through setPersist's function
      // (`PUT /native/admin/health/recorder`). No result: as setEnabled.
      std::optional<RecorderChange> setRecorder(bool enabled);
      // Adds a subscriber of the stream. The sampler thread sends it the
      // backfill and what follows.
      void subscribe(std::shared_ptr<Sink> sink);
      // The answer of a range, read from the ring on the calling thread
      // (positioned reads; no lock)
      std::vector<char> range(const RangePlan& plan) const;
      // The capacity of the ring the node holds: the span, or 0 when the
      // record is off (as the setting says: the sampler thread makes or
      // removes the file a moment after the setting changes)
      std::uint32_t capacity() const { return enabled() ? shared_->span : 0; }
      // What a range is clipped to, seconds: the configured span, which is
      // the capacity of the ring whenever the node holds one; a week when
      // the span is 0 (there is never a ring then, and every bucket is
      // empty)
      std::uint32_t rangeSpan() const { return shared_->span ? shared_->span : Ring::maxCapacity; }
      // The store's segment size and compactor thresholds, for
      // /native/admin/health/info. Set once by the node, before anything
      // asks (before the HTTP server starts); empty where there is no
      // store to ask.
      void setStoreSizes(const storage::store_sizes& sizes) { storeSizes_ = sizes; }
      const std::optional<storage::store_sizes>& storeSizes() const { return storeSizes_; }
      // The body of /native/admin/health/info, or nothing when the store's
      // sizes are not known
      std::optional<std::vector<char>> info() const;
      // The ring the node holds now; null when the record is off
      std::shared_ptr<Ring> ring() const;
      // `records`: samples made into records since the start, written to
      // the ring or (with the record off) only sent to the stream
      ServiceStats stats() const;
      // Stops the sampler thread and waits for it (it finishes the turn it
      // is in). Subscribers are closed. Ranges and the setting still
      // answer.
      void stop();

     private:
      struct Shared
      {
         // Where the ring file is, or would be
         std::filesystem::path path;
         // The configured span, seconds: the capacity of the ring when
         // there is one. 0: the node keeps no record.
         std::uint32_t span = 0;
         // The ring; null: the record is off. Written by the sampler
         // thread (and by the constructor) under ringMutex; a reader
         // copies the pointer under it and reads without it.
         mutable std::mutex      ringMutex;
         std::shared_ptr<Ring>   ring;
         std::mutex              mutex;
         std::condition_variable wake;
         // Under the mutex
         bool stop = false;
         bool poke = false;
         // Subscribers that have not had their backfill yet
         std::vector<std::shared_ptr<Sink>> joining;
         // The recorder setting as last asked for; the sampler thread
         // makes or removes the ring
         std::atomic<bool> enabled{true};
         // How many times the setting was changed: off and on again
         // before the sampler looked is still a ring removed and a new
         // one made
         std::atomic<std::uint32_t> changes{0};
         std::atomic<std::uint32_t> subscribers{0};
         std::atomic<std::uint64_t> records{0};
         std::atomic<std::uint64_t> busyNs{0};
         std::atomic<std::uint64_t> worstNs{0};
      };
      struct Sampler;
      std::shared_ptr<Shared>             shared_;
      std::thread                         thread_;
      std::optional<storage::store_sizes> storeSizes_;
      std::function<void(bool)>           persist_;
   };

   // The store's own sample as the record wants it
   StoreTotals storeTotalsOf(const storage::health_info& h);

   // The sampler's sources on a real node. Everything is read on the
   // sampler thread, once a second:
   //
   // * the chain's figures, peers, WebSockets, connections, requests and
   //   their time: the per-thread counters (HealthCounters.hpp);
   // * the six kinds of memory: `memory`, the measurement that
   //   /native/admin/perf reports, made here and REUSED FOR 100 TIMES WHAT
   //   IT COST: a measurement walks the process's mappings (6 to 50 ms with
   //   a large store), so consecutive records repeat the same six numbers
   //   until a new measurement is due, and the sampler spends at most 1% of
   //   its time on it;
   // * processor time and major faults: getrusage(RUSAGE_SELF);
   // * threads, storage bytes read and written: /proc/self/stat and
   //   /proc/self/io on Linux; proc_pidinfo(PROC_PIDTASKINFO) and
   //   proc_pid_rusage(RUSAGE_INFO_V2) on macOS;
   // * the volume: statvfs of the store's directory;
   // * machine memory: /proc/meminfo MemTotal and MemAvailable on Linux; on
   //   macOS hw.memsize and, as "available", the free and the inactive
   //   pages of host_statistics64(HOST_VM_INFO64);
   // * load: getloadavg; processors: those the process may run on;
   // * the store: the engine's passive health accessor (no lock a writer
   //   takes); segment ages against the store's clock, steady_clock.
   class SystemSources : public Sources
   {
     public:
      using MemoryFn = std::function<std::optional<std::array<std::uint64_t, 6>>()>;
      // `database`: the node's store, empty where there is none. `memory`:
      // resident bytes by kind (database, code, data, wasm memory, wasm
      // code, unclassified), or empty if it cannot be measured.
      SystemSources(std::optional<SharedDatabase> database,
                    std::filesystem::path         directory,
                    MemoryFn                      memory,
                    Counters&                     counters = Counters::global());
      Sample                       sample() override;
      std::optional<std::uint64_t> segments(std::vector<frame::Segment>& out) override;

      // A memory measurement is reused for this many times what it cost
      static constexpr int memoryReuseFactor = 100;

     private:
      std::optional<std::array<std::uint64_t, 6>> memory();

      std::optional<SharedDatabase> database_;
      std::filesystem::path         directory_;
      MemoryFn                      memoryFn_;
      Counters&                     counters_;
      std::uint16_t                 cpus_ = 0;
      // The last memory measurement, when it was made and what it cost
      struct Measured
      {
         std::optional<std::array<std::uint64_t, 6>> value;
         std::chrono::steady_clock::time_point       at;
         std::chrono::steady_clock::duration         cost;
      };
      std::optional<Measured>              measured_;
      std::vector<storage::health_segment> segmentBuffer_;
   };

   // The system calls behind SystemSources
   namespace sys
   {
      // Processor time, major faults, threads and storage I/O of this
      // process. (`memory` is the caller's.)
      ProcessTotals process();
      // Size and available bytes of the volume `directory` is on
      std::optional<std::pair<std::uint64_t, std::uint64_t>> volume(
          const std::filesystem::path& directory);
      // Machine memory and load. (`volume` is the caller's.)
      MachineTotals machine();
      // Processors the process may run on
      std::uint16_t cpus();
      // The clock the store stamps segments with, in milliseconds
      std::uint64_t storeClockMs();
   }  // namespace sys
}  // namespace psibase::health
