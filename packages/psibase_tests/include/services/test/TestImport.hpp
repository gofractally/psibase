#pragma once

#include <cstdint>
#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

namespace TestService
{
   struct TestImport : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"testimport"};
      static constexpr auto flags =
          psibase::CodeRow::allowSubjectiveMode | psibase::CodeRow::allowCallbackMode;

      void testPlain();
      void testRpc();
      void testCallback();
      void testImport(bool expectHandle);
   };
   PSIO_REFLECT(TestImport,
                method(testPlain),
                method(testRpc),
                method(testCallback),
                method(testImport, expectHandle))
}  // namespace TestService
