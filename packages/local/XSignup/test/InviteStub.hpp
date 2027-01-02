#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>
#include <psio/reflect.hpp>

#include <cstdint>
#include <string_view>
#include <vector>

namespace TestService
{
   // SAFETY: NOT THE LAYOUT OF ANY INVITATION STATEMENT. It is what the
   // stand-in was asked with, packed as the "statement" it answers, so
   // that a test sees what x-signup sent. X-signup reads none of it.
   struct InviteStubAsked
   {
      psibase::AccountNumber    child;
      std::vector<std::uint8_t> issuerKey;
      std::vector<std::uint8_t> temporaryKey;
      PSIO_REFLECT(InviteStubAsked, child, issuerKey, temporaryKey)
   };

   struct InviteStub : psibase::Service
   {
      static constexpr auto             service   = psibase::AccountNumber{"invitestub"};
      static constexpr std::string_view digestTag = "InviteStub digest:";
      static constexpr std::uint8_t     aborts    = 0xa1;
      static constexpr std::uint8_t     noRecord  = 0xa2;

      void hostStatement(psibase::AccountNumber    child,
                         std::vector<std::uint8_t> issuerKey,
                         std::vector<std::uint8_t> temporaryKey);
   };
   PSIO_REFLECT(InviteStub, method(hostStatement, child, issuerKey, temporaryKey))
}  // namespace TestService
