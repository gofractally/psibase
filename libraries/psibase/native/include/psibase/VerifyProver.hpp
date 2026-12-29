#pragma once

#include <psibase/Prover.hpp>
#include <psibase/block.hpp>

namespace psibase
{

   struct BlockContext;
   // Holds a proof to a producer's claim: it runs the claim's code on the
   // state it is handed, under the list it is handed (ForkDb.hpp,
   // ListedState: the verify services of the consensus record the claim
   // is of). The code is listed code: the list is asked before the store,
   // for the claim's code and for every code it calls
   // (doc/consensus/claims-build.md, 5.3, P1; 5.4, C1).
   struct VerifyProver : Prover
   {
      VerifyProver(BlockContext&                       bc,
                   std::vector<BlockHeaderAuthAccount> listed,
                   std::vector<char>                   proof)
          : bc(bc), listed(std::move(listed)), proof(std::move(proof))
      {
      }
      std::vector<char> prove(std::span<const char> data, const Claim& claim) const;
      virtual bool      remove(const Claim&) { return false; }
      virtual void                        get(std::vector<HeldKey>&) const {}
      virtual void      get(std::vector<ClaimKey>&) const {}
      BlockContext&                       bc;
      std::vector<BlockHeaderAuthAccount> listed;
      std::vector<char>                   proof;
      // For a test: the engine fails under the call of the verify service
      // (TransactionContext::engineFailsNext)
      bool engineFailsNext = false;
   };

}  // namespace psibase
