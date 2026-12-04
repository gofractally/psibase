#pragma once

// What the node's threads publish for the health sampler
// (gofractally/psibase#2396; doc/node-files/health-ring.md, "Counters and
// threads").
//
// The rule for every figure of the health record: the thread that produces
// it writes it to a block of its own, aligned and padded to 128 bytes, that
// no other thread writes, with a plain load and store on a relaxed atomic
// (it is the only writer, so nothing is lost and no lock-prefixed
// instruction runs). The sampler reads every block with relaxed loads once
// a second, sums them, and takes "in this second" as the difference from
// its previous sum. Nothing on the path of a block or of a request takes a
// lock, allocates, or writes a cache line another thread writes for these
// figures.
//
// A thread gets its block the first time it counts anything: that once it
// takes the registry's mutex. When a thread ends its totals are folded into
// the registry (under the same mutex, which only registration, the end of a
// thread and the sampler ever take).
//
// The gauges that only the chain's thread knows (the head, the irreversible
// block, peers) are in a block of their own that only that thread writes,
// each stored only when it changed.
//
// The worst block of a second is not a total, so it cannot be a difference.
// The sampler owns a line with a window number that it raises once a
// second; a thread that applies a block reads it (a line it never writes,
// changed once a second) and keeps "the worst and the largest block of
// window w" in its own block. The sampler raises the number and then takes
// what was kept for the window that just ended. A block whose figures are
// being stored during that instant can be missed or counted for the next
// second: the totals (blocks, transactions) are exact, the worst and the
// largest are a sample.

#include <psibase/HealthSample.hpp>

#include <atomic>
#include <cstddef>
#include <cstdint>
#include <mutex>
#include <vector>

namespace psibase::health
{
   // One thread's block. Written by that thread only.
   struct alignas(128) ThreadSlot
   {
      // Blocks this thread applied (validated or produced) and their
      // transactions
      std::atomic<std::uint64_t> blocksApplied{0};
      std::atomic<std::uint64_t> transactionsApplied{0};
      // The window the next three belong to
      std::atomic<std::uint64_t> window{0};
      std::atomic<std::uint32_t> worstUs{0};
      std::atomic<std::uint32_t> worstNumber{0};
      std::atomic<std::uint32_t> largestBytes{0};
      // Requests this thread made the reply of, and their handling time
      std::atomic<std::uint64_t> requests{0};
      std::atomic<std::uint64_t> requestTimeUs{0};
      // Connections and WebSockets this thread saw begin and end. One may
      // begin on one thread and end on another: only the sums mean
      // anything.
      std::atomic<std::uint64_t> connectionsOpened{0};
      std::atomic<std::uint64_t> connectionsClosed{0};
      std::atomic<std::uint64_t> websocketsOpened{0};
      std::atomic<std::uint64_t> websocketsClosed{0};
      // For the activity line of the log (gofractally/psibase#2401):
      // transactions that failed on this thread, requests this thread
      // answered with a 5xx, and the slowest block this thread applied in
      // the activity window `activityWindow`
      std::atomic<std::uint64_t> transactionsFailed{0};
      std::atomic<std::uint64_t> requestsFailed{0};
      std::atomic<std::uint64_t> activityWindow{0};
      std::atomic<std::uint32_t> slowestUs{0};
      std::atomic<std::uint32_t> slowestNumber{0};

      // total += n, by the only writer: a load and a store, no lock prefix
      static void add(std::atomic<std::uint64_t>& total, std::uint64_t n)
      {
         total.store(total.load(std::memory_order_relaxed) + n, std::memory_order_relaxed);
      }
   };
   static_assert(sizeof(ThreadSlot) == 128, "a thread's figures fit one block");
   static_assert(alignof(ThreadSlot) == 128);

   // The chain thread's gauges. Written by the chain's thread only.
   struct alignas(128) ChainGauges
   {
      // 1 once the chain has a head block
      std::atomic<std::uint32_t> hasChain{0};
      std::atomic<std::uint32_t> headBlock{0};
      std::atomic<std::uint32_t> headBlockTime{0};
      std::atomic<std::uint32_t> irreversibleBlock{0};
      std::atomic<std::uint32_t> peers{0};

      // to = value unless it is that already: a gauge that does not change
      // leaves its line clean
      static void set(std::atomic<std::uint32_t>& to, std::uint32_t value)
      {
         if (to.load(std::memory_order_relaxed) != value)
            to.store(value, std::memory_order_relaxed);
      }
   };

   // The sampler's line: the window number. Written by the sampler only.
   struct alignas(128) SamplerLine
   {
      std::atomic<std::uint64_t> window{0};
   };

   // The activity line's own line: its window number. Written by the one
   // thread that writes the activity line (ActivityLog), once an interval.
   struct alignas(128) ActivityLine
   {
      // (1: a thread's block starts at window 0, so its first block opens
      // the window)
      std::atomic<std::uint64_t> window{1};
   };

   // What the activity line is made of: totals since the process started,
   // and the slowest block of the window that just ended
   struct ActivityTotals
   {
      std::uint64_t blocks             = 0;
      std::uint64_t transactions       = 0;
      std::uint64_t transactionsFailed = 0;
      std::uint64_t requests           = 0;
      std::uint64_t requestsFailed     = 0;
      // 0, 0: no block in the window
      std::uint32_t slowestBlockUs     = 0;
      std::uint32_t slowestBlockNumber = 0;
   };

   // What the sampler reads of the counters
   struct CounterTotals
   {
      NodeTotals node;
      HttpTotals http;
   };

   class Counters
   {
     public:
      Counters()                           = default;
      Counters(const Counters&)            = delete;
      Counters& operator=(const Counters&) = delete;
      ~Counters();

      // The process's counters. A process runs one node. Never destroyed.
      static Counters& global();

      // A block for the calling thread, registered. Takes the mutex.
      ThreadSlot* attach();
      // The thread ends: its totals are kept, its block is freed. Takes the
      // mutex.
      void detach(ThreadSlot* slot);

      // A block was applied (validated or produced) by the thread that owns
      // `slot`: it took `micros`, is `bytes` long as stored and has
      // `transactions` transactions. No lock, no allocation, no write to a
      // line another thread writes.
      void blockApplied(ThreadSlot&   slot,
                        std::uint32_t number,
                        std::uint64_t micros,
                        std::uint64_t bytes,
                        std::uint64_t transactions)
      {
         ThreadSlot::add(slot.blocksApplied, 1);
         ThreadSlot::add(slot.transactionsApplied, transactions);
         auto us     = static_cast<std::uint32_t>(micros > 0xffffffffu ? 0xffffffffu : micros);
         auto size   = static_cast<std::uint32_t>(bytes > 0xffffffffu ? 0xffffffffu : bytes);
         auto window = sampler_.window.load(std::memory_order_relaxed);
         auto relax  = std::memory_order_relaxed;
         // The slowest block of the activity window, kept as the worst
         // block of the second is below
         auto activityWindow = activity_.window.load(relax);
         if (slot.activityWindow.load(relax) != activityWindow)
         {
            slot.slowestUs.store(us, relax);
            slot.slowestNumber.store(number, relax);
            slot.activityWindow.store(activityWindow, relax);
         }
         else if (us > slot.slowestUs.load(relax) || slot.slowestNumber.load(relax) == 0)
         {
            slot.slowestUs.store(us, relax);
            slot.slowestNumber.store(number, relax);
         }
         if (slot.window.load(relax) != window)
         {
            // the first block of a new window
            slot.worstUs.store(us, relax);
            slot.worstNumber.store(number, relax);
            slot.largestBytes.store(size, relax);
            slot.window.store(window, relax);
         }
         else
         {
            if (us > slot.worstUs.load(relax) || slot.worstNumber.load(relax) == 0)
            {
               slot.worstUs.store(us, relax);
               slot.worstNumber.store(number, relax);
            }
            if (size > slot.largestBytes.load(relax))
               slot.largestBytes.store(size, relax);
         }
      }

      // The head as the chain's thread sees it. `headBlockTime`: unix
      // seconds. Chain thread only.
      void setHead(bool          hasChain,
                   std::uint32_t headBlock,
                   std::uint32_t headBlockTime,
                   std::uint32_t irreversibleBlock)
      {
         ChainGauges::set(chain_.hasChain, hasChain);
         ChainGauges::set(chain_.headBlock, headBlock);
         ChainGauges::set(chain_.headBlockTime, headBlockTime);
         ChainGauges::set(chain_.irreversibleBlock, irreversibleBlock);
      }
      // The irreversible block alone. Chain thread only.
      void setIrreversible(std::uint32_t irreversibleBlock)
      {
         ChainGauges::set(chain_.irreversibleBlock, irreversibleBlock);
      }
      // Connected peers. Chain thread only.
      void setPeers(std::size_t peers)
      {
         ChainGauges::set(chain_.peers,
                          static_cast<std::uint32_t>(peers > 0xffffffffu ? 0xffffffffu : peers));
      }

      // The sampler's read: ends the window and takes its worst and largest
      // block; sums every thread's block. One caller (the sampler thread),
      // once a second. Takes the registry's mutex, which no counting path
      // takes.
      CounterTotals sample();

      // The activity line's read (gofractally/psibase#2401): the totals,
      // and the slowest block since the previous call. Ends the activity
      // window. One caller (the thread that writes the activity line),
      // once an interval. Takes the registry's mutex, which no counting
      // path takes; does not touch the sampler's window.
      ActivityTotals activity();

      // How many threads have a block now (for tests)
      std::size_t threads() const;
      // Where a thread's block, the chain's gauges and the sampler's line
      // lie (for the test that they share no cache line)
      const ChainGauges* chainAddress() const { return &chain_; }
      const SamplerLine* samplerAddress() const { return &sampler_; }
      const ActivityLine* activityAddress() const { return &activity_; }

     private:
      ChainGauges chain_;
      SamplerLine sampler_;
      ActivityLine activity_;
      mutable std::mutex       mutex_;
      std::vector<ThreadSlot*> slots_;
      // The totals of threads that have ended
      struct Retired
      {
         std::uint64_t blocksApplied       = 0;
         std::uint64_t transactionsApplied = 0;
         std::uint64_t requests            = 0;
         std::uint64_t requestTimeUs       = 0;
         std::uint64_t connectionsOpened   = 0;
         std::uint64_t connectionsClosed   = 0;
         std::uint64_t websocketsOpened    = 0;
         std::uint64_t websocketsClosed    = 0;
         std::uint64_t transactionsFailed  = 0;
         std::uint64_t requestsFailed      = 0;
      } retired_;
   };

   // The calling thread's block of the process's counters. The first call
   // on a thread registers it (the registry's mutex, once per thread);
   // every later call is a thread-local load.
   ThreadSlot& threadSlot();

   // ---- what the node's paths call ----

   // The calling thread applied (validated or produced) a block
   inline void blockApplied(std::uint32_t number,
                            std::uint64_t micros,
                            std::uint64_t bytes,
                            std::uint64_t transactions)
   {
      Counters::global().blockApplied(threadSlot(), number, micros, bytes, transactions);
   }
   // A transaction failed on the calling thread
   inline void transactionFailed()
   {
      ThreadSlot::add(threadSlot().transactionsFailed, 1);
   }
   // The calling thread made the reply of a request that took `micros`
   // from being read whole. `failed`: the reply is a 5xx.
   inline void requestAnswered(std::uint64_t micros, bool failed = false)
   {
      auto& slot = threadSlot();
      ThreadSlot::add(slot.requests, 1);
      ThreadSlot::add(slot.requestTimeUs, micros);
      if (failed)
         ThreadSlot::add(slot.requestsFailed, 1);
   }
   // An accepted connection begins or ends (a WebSocket that came from
   // one counts as one for as long as it lives)
   inline void connectionOpened()
   {
      ThreadSlot::add(threadSlot().connectionsOpened, 1);
   }
   inline void connectionClosed()
   {
      ThreadSlot::add(threadSlot().connectionsClosed, 1);
   }
   // A WebSocket of the node's socket set begins or ends
   inline void websocketOpened()
   {
      ThreadSlot::add(threadSlot().websocketsOpened, 1);
   }
   inline void websocketClosed()
   {
      ThreadSlot::add(threadSlot().websocketsClosed, 1);
   }
}  // namespace psibase::health
