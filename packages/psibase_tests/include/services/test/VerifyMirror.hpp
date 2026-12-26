#pragma once

#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

namespace TestService
{
   /// A verify service for tests of EVIDENCE in a transaction (a claim that
   /// a verify service checks against a proof before any action runs).
   ///
   /// It accepts a proof that is exactly the claim's bytes in REVERSE order
   /// (a claim of at least one byte), and aborts otherwise: a rule a test
   /// can meet and can miss on purpose, with no key and no other chain.
   /// Where it accepts it answers `true`, as every verify service does.
   ///
   /// So that a test app's own account can run it and still take that app's
   /// own action in the same transaction, EVERY OTHER ACTION IS ACCEPTED AND
   /// DOES NOTHING. It keeps no state and is for tests only.
   struct VerifyMirror : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"v-mirror"};
      static constexpr auto flags   = psibase::CodeRow::isVerify;
      bool                  verifySys(psibase::Checksum256 transactionHash,
                                      psibase::Claim       claim,
                                      std::vector<char>    proof);
   };
   PSIO_REFLECT(VerifyMirror, method(verifySys, transactionHash, claim, proof))
}  // namespace TestService
