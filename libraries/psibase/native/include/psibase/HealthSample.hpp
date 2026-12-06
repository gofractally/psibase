#pragma once

// What one sample of the health sampler holds, and how a sample becomes a
// record (gofractally/psibase#2396; doc/node-files/health-ring.md, "Time,
// and 'in this second'"). No I/O and no clock here: the rules of the record
// (differences, flags, the sequence number) and nothing else, as the Rust
// node's `Recorder` (rust/node/psinode-native/src/health/sampler.rs).

#include <psibase/HealthRecord.hpp>

#include <array>
#include <optional>
#include <utility>

namespace psibase::health
{
   // The chain's figures: totals since the process started, gauges, and the
   // worst and the largest block of the window that just ended
   struct NodeTotals
   {
      bool          hasChain            = false;
      std::uint32_t headBlock           = 0;
      std::uint32_t headBlockTime       = 0;
      std::uint32_t irreversibleBlock   = 0;
      std::uint64_t blocksApplied       = 0;
      std::uint64_t transactionsApplied = 0;
      std::uint32_t worstBlockUs        = 0;
      std::uint32_t worstBlockNumber    = 0;
      std::uint32_t largestBlockBytes   = 0;
      std::uint32_t peers               = 0;
      std::uint32_t websockets          = 0;
   };

   // The HTTP threads' figures, summed
   struct HttpTotals
   {
      // Connections open now (WebSockets included)
      std::uint64_t connections = 0;
      // Requests answered since the start
      std::uint64_t requests = 0;
      // Their handling time, microseconds, since the start
      std::uint64_t requestTimeUs = 0;
   };

   // The process's own figures
   struct ProcessTotals
   {
      // Resident bytes by kind: database, code, data, wasm memory, wasm
      // code, unclassified. Empty: could not be measured.
      std::optional<std::array<std::uint64_t, 6>> memory;
      // Processor time used since the start, microseconds
      std::uint64_t cpuUserUs   = 0;
      std::uint64_t cpuSystemUs = 0;
      std::uint32_t threads     = 0;
      // Major page faults since the start
      std::uint64_t majorPageFaults = 0;
      // Bytes read from and written to storage since the start. Empty:
      // the platform does not say.
      std::optional<std::pair<std::uint64_t, std::uint64_t>> io;
   };

   // The machine's figures. Each empty: could not be read.
   struct MachineTotals
   {
      // Size and available bytes of the volume the store is on
      std::optional<std::pair<std::uint64_t, std::uint64_t>> volume;
      // Total and available memory, MiB
      std::optional<std::pair<std::uint32_t, std::uint32_t>> memoryMib;
      // The 1-minute load average times 100
      std::optional<std::uint16_t> loadX100;
      std::uint16_t                cpus = 0;
   };

   // The store's figures: gauges as they are, totals since the store was
   // opened
   struct StoreTotals
   {
      std::uint64_t storeSize               = 0;
      std::uint64_t storeLimit              = 0;
      std::uint8_t  limitKind               = 0;
      bool          cannotGrow              = false;
      bool          compactor               = false;
      std::uint8_t  priorShutdown           = 0;
      std::uint32_t sessions                = 0;
      std::uint32_t recycledQueue           = 0;
      std::uint32_t segments                = 0;
      std::uint32_t segmentsFree            = 0;
      std::uint32_t segmentsActive          = 0;
      std::uint32_t segmentsReadOnly        = 0;
      std::uint32_t segmentsPending         = 0;
      std::uint32_t segmentsQueued          = 0;
      std::uint32_t segmentsPinned          = 0;
      std::uint32_t segmentsCompactable     = 0;
      std::uint64_t reclaimable             = 0;
      std::uint32_t oldestReaderLag         = 0;
      std::uint64_t compactorHeartbeatAgeMs = 0;
      std::uint32_t controlBlockZones       = 0;
      std::uint64_t cacheDifficulty         = 0;
      // Totals
      std::uint64_t                         bytesWritten  = 0;
      // Bytes the store's compactor has copied (the store's
      // compactor_bytes_copied)
      std::uint64_t                         compactorBytesCopied = 0;
      std::uint64_t                         mlockFailures = 0;
      std::array<std::uint64_t, operations> operationCounts{};
   };

   // Everything of one sample
   struct Sample
   {
      NodeTotals    node;
      HttpTotals    http;
      ProcessTotals process;
      MachineTotals machine;
      // Empty: the store's figures are not available
      std::optional<StoreTotals> store;
   };

   // Turns samples into records: the differences, the flags, the sequence
   // number.
   class Recorder
   {
     public:
      // The recorder was turned off: the next record says so and takes no
      // difference from before
      void turnedOff()
      {
         wasOff_ = true;
         previous_.reset();
      }
      // Records written since the start
      std::uint32_t seq() const { return seq_; }

      // The record of second `time` from `sample`. `clockBack`: the clock
      // was seen to go back since the previous record (a record whose time
      // is not after the previous record's says so by itself).
      Record record(std::uint64_t time, const Sample& sample, bool clockBack);

     private:
      std::optional<Sample> previous_;
      // The previous record's time
      std::uint64_t lastTime_ = 0;
      std::uint32_t seq_      = 0;
      bool          started_  = false;
      bool          wasOff_   = false;
   };
}  // namespace psibase::health
