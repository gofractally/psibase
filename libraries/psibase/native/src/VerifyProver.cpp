#include <psibase/ActionContext.hpp>
#include <psibase/BlockContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/VerifyProver.hpp>
#include <psibase/serviceEntry.hpp>

std::vector<char> psibase::VerifyProver::prove(std::span<const char> data, const Claim& claim) const
{
   // A claim that names no code has exactly the empty proof (L4 of
   // doc/consensus/header-v2.md): no code is asked, and a proof of any
   // bytes is refused. It was taken: a block's signature is in no hash, so
   // anyone handing on a block of a producer without a key could put
   // bytes there, and every node stored them and sent them on. Every
   // proof a node holds to a claim outside a transaction comes through
   // here: a block's signature, a commit to a delta set, a signed
   // message, a signature in a BlockConfirm.
   if (claim.namesNoCode())
   {
      check(proof.empty(), noServiceProof);
      return {};
   }
   SignedTransaction  tx;
   TransactionTrace   trace;
   // A producer's claim: the checker is listed code, and the list is asked
   // before the store (doc/consensus/claims-build.md, 5.3, P1).
   TransactionContext tc{bc, tx, trace, DbMode::verifyListed()};
   tc.listed          = listed;
   tc.engineFailsNext = engineFailsNext;
   tc.execVerifyProof(sha256(data.data(), data.size()), claim, proof);
   return proof;
}
