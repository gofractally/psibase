#pragma once

#include <cstdint>
#include <psibase/Service.hpp>

namespace LocalService
{
   /// The history indexer of a node (gofractally/psibase#2311, section 4).
   ///
   /// History is outside consensus in how long it is kept, so what stores
   /// and indexes it is the node's own service. The node calls `run` once
   /// for each block, on a thread of its own beside the chain's; the call
   /// lasts as long as the block. It registers a region of this service's
   /// memory, which the chain thread writes the block's history events
   /// straight into as they are emitted, and reads them there, at most one
   /// transaction behind. What it writes is the block's history database
   /// and is stored with the block.
   struct XIndex : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-index"};

      /// The size of the region. When it is full the chain thread waits
      /// for this service to catch up and reuses it. The events of one
      /// transaction have to fit in it.
      static constexpr std::uint32_t regionBytes = 16 * 1024 * 1024;

      /// Called by the node and by nobody else.
      void run(std::uint32_t blockNum);
   };
   PSIO_REFLECT(XIndex, method(run, blockNum))
}  // namespace LocalService
