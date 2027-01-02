#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/nativeTables.hpp>
#include <psio/reflect.hpp>
#include <services/local/XSignupAsksInvite.hpp>

#include <cstddef>
#include <cstdint>
#include <string_view>
#include <type_traits>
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
      std::vector<std::uint8_t> filler;
      PSIO_REFLECT(InviteStubAsked, child, issuerKey, temporaryKey, filler)
   };

   struct InviteStubCalls
   {
      std::uint32_t made = 0;
      PSIO_REFLECT(InviteStubCalls, made)
   };
   using InviteStubCallsTable = psibase::Table<InviteStubCalls, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(InviteStubCallsTable)

   struct InviteStub : psibase::Service
   {
      static constexpr auto service      = psibase::AccountNumber{"invite"};
      static constexpr auto serviceFlags = psibase::CodeRow::isPrivileged |
                                           psibase::CodeRow::allowSubjectiveMode;
      using Subjective                   = psibase::SubjectiveTables<InviteStubCallsTable>;
      using DeclaredAnswer               = std::invoke_result_t<
          decltype(&LocalService::AsksInvite::StatementAsked::hostStatement),
          LocalService::AsksInvite::StatementAsked&,
          psibase::AccountNumber,
          std::vector<std::uint8_t>,
          std::vector<std::uint8_t>>;

      static constexpr std::string_view digestTag     = "InviteStub digest:";
      static constexpr std::uint8_t     aborts        = 0xa1;
      static constexpr std::uint8_t     refuses       = 0xa2;
      static constexpr std::uint8_t     isLong        = 0xa3;
      static constexpr std::uint8_t     refusesFilled = 0xa4;
      static constexpr std::uint8_t     tooLong       = 0xa5;
      static constexpr std::uint8_t     isEmpty       = 0xa6;
      static constexpr std::uint16_t    refusedAs     = 0x0207;
      static constexpr std::size_t      longBy        = 600;
      static constexpr std::size_t      tooLongBy     = 1100;

      DeclaredAnswer hostStatement(psibase::AccountNumber    child,
                                   std::vector<std::uint8_t> issuerKey,
                                   std::vector<std::uint8_t> temporaryKey);
   };
   PSIO_REFLECT(InviteStub, method(hostStatement, child, issuerKey, temporaryKey))
   PSIBASE_REFLECT_TABLES(InviteStub, InviteStub::Subjective)

   struct InviteStubRaw : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"inviteraw"};

      void hostStatement(psibase::AccountNumber    child,
                         std::vector<std::uint8_t> issuerKey,
                         std::vector<std::uint8_t> temporaryKey);
   };
   PSIO_REFLECT(InviteStubRaw, method(hostStatement, child, issuerKey, temporaryKey))
}  // namespace TestService
