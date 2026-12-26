#pragma once

#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/verifier.hpp>

namespace SystemService
{
   /// Verifies ECDSA signatures made with secp256r1 (P-256) keys, with
   /// BearSSL: the second verifier for the curve, which an account may
   /// choose in auth-sig in place of the default, verify-r1.
   ///
   /// Which verifiers a key may use is defined in psibase/verifier.hpp.
   struct VerifyBr1 : psibase::Service
   {
      static constexpr auto     service      = psibase::verifier::br1;
      static constexpr uint64_t serviceFlags = psibase::CodeRow::isVerify;

      /// Answers `true` (the one byte 01) where the proof is the key's
      /// signature of the hash, and aborts with its reason otherwise: it
      /// never answers `false`. Whoever asks takes `true` and nothing else
      /// (doc/consensus/claims-build.md, 3.2 and 3.3).
      bool verifySys(psibase::Checksum256 transactionHash,
                     psibase::Claim       claim,
                     std::vector<char>    proof);
   };
   PSIO_REFLECT(VerifyBr1, method(verifySys, transactionHash, claim, proof))
   PSIBASE_REFLECT_TABLES(VerifyBr1)
}  // namespace SystemService
