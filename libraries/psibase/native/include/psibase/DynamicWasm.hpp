#pragma once

#include <cstdint>
#include <span>
#include <vector>

namespace psibase
{
   struct VMOptions;
   struct TransactionContext;

   // Execute one isolated child of a verifier. The caller checks proof mode
   // and charges a service slot and call depth. The child has no access to
   // the transaction context. It is used only to register the watchdog.
   std::vector<char> executeDynamicWasm(std::span<const char> wasm,
                                        std::span<const char> input,
                                        const VMOptions&      options,
                                        std::uint8_t          vmVersion,
                                        std::uint32_t         stack,
                                        std::uint64_t         fuel,
                                        TransactionContext*   transaction);
}  // namespace psibase
