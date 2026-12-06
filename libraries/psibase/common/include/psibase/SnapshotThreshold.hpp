#pragma once

#include <cstddef>
#include <psibase/block.hpp>
#include <variant>

namespace psibase::snapshot
{
   // How many distinct current producers must have signed a state checksum
   // for a snapshot to be taken as the chain's: enough that at least one of
   // them is honest. A BFT set of n tolerates f = ceil(n / 3) - 1 faulty
   // producers (its quorum is n * 2 / 3 + 1), so f + 1 = ceil(n / 3)
   // = (n + 2) / 3. Under CFT no producer is faulty: 1.
   //
   // The same number in every place that counts these signatures: the node
   // (ProducerSet::weak_threshold), create-snapshot, load-snapshot, and the
   // Rust node. doc/consensus/vectors/snapshot-signature-threshold.json
   // pins it for both test suites (gofractally/psibase#2424: load-snapshot
   // asked for n / 3 + 1, one more than this when n is a multiple of 3).
   inline std::size_t signatureThreshold(const BftConsensus& c)
   {
      return (c.producers.size() + 2) / 3;
   }
   inline std::size_t signatureThreshold(const CftConsensus&)
   {
      return 1;
   }
   inline std::size_t signatureThreshold(const Consensus& consensus)
   {
      return std::visit([](const auto& c) { return signatureThreshold(c); }, consensus.data);
   }
}  // namespace psibase::snapshot
