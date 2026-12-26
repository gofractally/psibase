#pragma once

#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

namespace TestService
{
   struct VerifyWithCall : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"verifycall"};
      static constexpr auto flags   = psibase::CodeRow::isVerify;
      bool                  verifySys(psibase::Checksum256 transactionHash,
                                      psibase::Claim       claim,
                                      std::vector<char>    proof);
   };
   PSIO_REFLECT(VerifyWithCall, method(verifySys, transactionHash, claim, proof))
}  // namespace TestService
