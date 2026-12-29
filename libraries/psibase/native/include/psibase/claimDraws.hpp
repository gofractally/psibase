#pragma once

#include <cstdint>

// WHAT THE NODE TAKES OF A COUNTED RUN OF VERIFY CODE FOR ITS CALLS TO THE
// NODE (doc/consensus/claims-build.md, 4.1, "The node's calls"), beside
// what the engine counts for the operators the code runs
// (vm_wasmtime::claimOperatorCosts). The numbers are the rule, the same in
// both node programs (the Rust node's `psizam::engine::claim_draws`). What
// a code the run calls and a page of memory cost hang on the chain's pair
// and are not here (ClaimDraws, TransactionContext.hpp).
namespace psibase::claim_draws
{
   // A call to the node, taken before the call is looked at; not an abort
   inline constexpr std::uint64_t call = 500;
   // Each byte the node copies out of or into the caller's memory
   inline constexpr std::uint64_t byteCopied = 1;
   // Each byte `sha256` hashes
   inline constexpr std::uint64_t byteHashed = 20;
   // How many bytes a page of memory is: an instance holds as many pages
   // as its memory has of these, a part of one counting as one ("Memory")
   inline constexpr std::uint64_t pageBytes = 65536;
}  // namespace psibase::claim_draws
