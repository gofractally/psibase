#pragma once

// What the tester reports of a service's linear memory (TestChain::
// memoryStats). The node's side of it is native/include/psibase/
// MemoryWatch.hpp.

#include <psio/reflect.hpp>

#include <cstdint>
#include <limits>

namespace psibase
{
   inline constexpr std::uint32_t wasmPageBytes = 65536;

   /// The instances of one service since the watch was last reset. Only
   /// instances that have been discarded are counted: a transaction's are
   /// once it has been pushed, a query's once it has been answered.
   struct MemoryStats
   {
      /// Instances that ran: each is one transaction context that entered
      /// the service, however many actions and nested calls it then took.
      std::uint64_t instances = 0;
      /// The largest memory any of them had, in 64 KiB pages.
      std::uint32_t maxPages = 0;
      /// The largest memory any of them started with: what the module
      /// declares. It differs from maxPages only if a memory.grow succeeded.
      std::uint32_t initialPages = 0;
      /// Instances whose memory was larger when they ended than when they
      /// started: in each, at least one memory.grow of at least one page
      /// succeeded. (The engine does not count the calls themselves.)
      std::uint64_t grownInstances = 0;
      /// The pages those instances gained, added up.
      std::uint64_t grownPages = 0;
      /// The lowest address of a byte that was not zero when an instance
      /// ended, over all of them; noAddress if every memory was all zero.
      /// A new memory is zero except for the module's data, so in a module
      /// whose stack is below its data (wasm-ld --stack-first, what a Rust
      /// service is linked with) this is how far down the stack was
      /// written: the stack used is the stack's top minus this. It is a
      /// lower bound of the stack used, since a frame that was reserved and
      /// never written, or written with zeros, does not show.
      std::uint32_t lowestTouched = noAddress;
      /// One past the highest address of a byte that was not zero when an
      /// instance ended, over all of them; 0 if every memory was all zero.
      /// With the heap above data and stack, this is how far the heap was
      /// written: the heap used is this minus the heap's base (the same
      /// lower bound).
      std::uint32_t highestTouched = 0;
      /// The most memory any one instance had written when it ended, in
      /// bytes: its 64-byte blocks that held a byte that was not zero, times
      /// 64. Stack, data and heap together, wherever they lie. The two
      /// addresses above say where the outermost writes were; an allocator
      /// that keeps a record at the end of its memory (dlmalloc does) puts
      /// highestTouched there however little was allocated, and this is
      /// then the better measure of what the instance needed.
      std::uint32_t mostTouched = 0;

      static constexpr std::uint32_t noAddress = std::numeric_limits<std::uint32_t>::max();

      PSIO_REFLECT(MemoryStats,
                   instances,
                   maxPages,
                   initialPages,
                   grownInstances,
                   grownPages,
                   lowestTouched,
                   highestTouched,
                   mostTouched)
   };
}  // namespace psibase
