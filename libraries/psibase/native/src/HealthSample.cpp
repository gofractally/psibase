// A health sample turned into a record (gofractally/psibase#2396).
// Node-local: not consensus.

#include <psibase/HealthSample.hpp>

#include <algorithm>

namespace psibase::health
{
   namespace
   {
      std::uint32_t sat32(std::uint64_t value)
      {
         return static_cast<std::uint32_t>(std::min<std::uint64_t>(value, 0xffffffffu));
      }
      std::uint16_t sat16(std::uint64_t value)
      {
         return static_cast<std::uint16_t>(std::min<std::uint64_t>(value, 0xffffu));
      }
      // Totals only grow; a wrapped difference is still the difference
      std::uint64_t delta(std::uint64_t now, std::uint64_t then)
      {
         return now - then;
      }
   }  // namespace

   Record Recorder::record(std::uint64_t time, const Sample& sample, bool clockBack)
   {
      Record r;
      r.time = time;
      r.seq  = seq_;
      if (!started_)
         r.flags |= flags::first;
      if (started_ && (clockBack || time <= lastTime_))
         r.flags |= flags::clockBack;
      if (wasOff_)
         r.flags |= flags::wasOff;
      // Without a previous sample every difference is 0
      const Sample& before = previous_ ? *previous_ : sample;

      // chain
      const auto& n = sample.node;
      if (!n.hasChain)
         r.flags |= flags::noChain;
      r.head_block           = n.headBlock;
      r.head_block_time      = n.headBlockTime;
      r.irreversible_block   = n.irreversibleBlock;
      r.blocks_applied       = sat32(delta(n.blocksApplied, before.node.blocksApplied));
      r.transactions_applied = sat32(delta(n.transactionsApplied, before.node.transactionsApplied));
      if (previous_)
      {
         r.worst_block_us      = n.worstBlockUs;
         r.worst_block_number  = n.worstBlockNumber;
         r.largest_block_bytes = n.largestBlockBytes;
      }
      r.peers            = sat16(n.peers);
      r.http_connections = sat16(sample.http.connections);
      r.websockets       = n.websockets;
      r.requests         = sat32(delta(sample.http.requests, before.http.requests));
      r.request_time_us  = sat32(delta(sample.http.requestTimeUs, before.http.requestTimeUs));

      // process
      const auto& p = sample.process;
      if (p.memory)
      {
         const auto& m         = *p.memory;
         r.memory_database     = m[0];
         r.memory_code         = m[1];
         r.memory_data         = m[2];
         r.memory_wasm_memory  = m[3];
         r.memory_wasm_code    = m[4];
         r.memory_unclassified = m[5];
      }
      else
         r.flags |= flags::noMemory;
      r.cpu_user_us       = sat32(delta(p.cpuUserUs, before.process.cpuUserUs));
      r.cpu_system_us     = sat32(delta(p.cpuSystemUs, before.process.cpuSystemUs));
      r.threads           = sat16(p.threads);
      r.major_page_faults = sat32(delta(p.majorPageFaults, before.process.majorPageFaults));
      if (!p.io)
         r.flags |= flags::noIo;
      else if (before.process.io)
      {
         r.read_bytes    = sat32(delta(p.io->first, before.process.io->first));
         r.written_bytes = sat32(delta(p.io->second, before.process.io->second));
      }

      // disk and machine
      const auto& m = sample.machine;
      if (m.volume)
      {
         r.volume_size = m.volume->first;
         r.volume_free = m.volume->second;
      }
      else
         r.flags |= flags::noMachine;
      if (m.memoryMib)
      {
         r.machine_memory_mib      = m.memoryMib->first;
         r.machine_memory_free_mib = m.memoryMib->second;
      }
      else
         r.flags |= flags::noMachine;
      if (m.loadX100)
         r.load_x100 = *m.loadX100;
      else
         r.flags |= flags::noMachine;
      r.cpus = m.cpus;

      // store
      if (!sample.store)
         r.flags |= flags::noStore;
      else
      {
         const auto& s                = *sample.store;
         r.store_size                 = s.storeSize;
         r.store_limit                = s.storeLimit;
         r.limit_kind                 = s.limitKind;
         r.cannot_grow                = s.cannotGrow;
         r.compactor                  = s.compactor;
         r.prior_shutdown             = s.priorShutdown;
         r.sessions                   = sat16(s.sessions);
         r.recycled_queue             = sat16(s.recycledQueue);
         r.segments                   = s.segments;
         r.segments_free              = s.segmentsFree;
         r.segments_active            = s.segmentsActive;
         r.segments_read_only         = s.segmentsReadOnly;
         r.segments_pending           = s.segmentsPending;
         r.segments_queued            = s.segmentsQueued;
         r.segments_pinned            = s.segmentsPinned;
         r.segments_compactable       = s.segmentsCompactable;
         r.reclaimable                = s.reclaimable;
         r.oldest_reader_lag          = s.oldestReaderLag;
         r.compactor_heartbeat_age_ms = sat32(s.compactorHeartbeatAgeMs);
         r.control_block_zones        = sat16(s.controlBlockZones);
         // The store's threshold is 64 bits wide: its high half
         r.cache_difficulty = static_cast<std::uint32_t>(s.cacheDifficulty >> 32);
         // (a store that appeared since the previous sample has no totals
         // to take a difference from)
         if (before.store)
         {
            const auto& b    = *before.store;
            r.store_written  = sat32(delta(s.bytesWritten, b.bytesWritten));
            r.store_compacted = sat32(delta(s.compactorBytesCopied, b.compactorBytesCopied));
            r.mlock_failures = sat16(delta(s.mlockFailures, b.mlockFailures));
            for (std::size_t kind = 0; kind < operations; ++kind)
               operation(r, kind) = sat32(delta(s.operationCounts[kind], b.operationCounts[kind]));
         }
      }

      previous_ = sample;
      lastTime_ = time;
      ++seq_;
      started_ = true;
      wasOff_  = false;
      return r;
   }
}  // namespace psibase::health
