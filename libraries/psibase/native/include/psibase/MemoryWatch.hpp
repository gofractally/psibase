#pragma once

// What the linear memory of each service's instances came to, for tests.
//
// A service runs in one instance per transaction context (TransactionContext::
// getExecutionContext): the instance and its memory are made when the service
// is first entered there and discarded with the context. A memory never
// shrinks, so its size when the instance is discarded is the largest it had.
//
// This is a tool of the tester (psitest). A SystemContext has a watch or has
// none; a node has none, and then an instance costs one comparison of a
// pointer where it is made and one where it is discarded. Nothing here is
// visible to a service and nothing reaches a block, the state or a trace.
//
// Only the wasmtime engine reports to a watch.

#include <psibase/AccountNumber.hpp>
#include <psibase/MemoryStats.hpp>

#include <cstdint>
#include <map>
#include <mutex>
#include <optional>
#include <span>

namespace psibase
{
   struct MemoryWatch
   {
      /// An instance of `service` is being discarded. `initialPages` is the
      /// size its memory had when it was made, `memory` is the memory now.
      void record(AccountNumber service, std::uint32_t initialPages, std::span<const char> memory);

      MemoryStats stats(AccountNumber service) const;
      std::map<AccountNumber, MemoryStats> all() const;
      /// Forgets what was recorded. Limits stay.
      void reset();

      /// From now on a new instance of `service` may have at most `pages`
      /// pages of memory, where the chain's own limit (WasmConfigRow) is not
      /// lower still; nullopt removes the limit. The chain's configuration
      /// and the compiled module are untouched. A module that declares more
      /// than `pages` cannot be instantiated; one that asks for more with
      /// memory.grow is refused as it would be at the chain's limit: the
      /// instruction returns -1.
      void limit(AccountNumber service, std::optional<std::uint32_t> pages);
      std::optional<std::uint32_t> limit(AccountNumber service) const;

     private:
      mutable std::mutex                     mutex;
      std::map<AccountNumber, MemoryStats>   recorded;
      std::map<AccountNumber, std::uint32_t> limits;
   };
}  // namespace psibase
