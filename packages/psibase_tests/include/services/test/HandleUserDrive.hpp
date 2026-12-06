#pragma once

#include <cstdint>
#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

namespace TestService
{
   // An UNPRIVILEGED driver (no CodeRow::isPrivileged). It drives HandleUser
   // through two run modes in one transaction. If an ordinary service may not
   // request runModeCallback / runModeRpc at all, these calls fail here, which
   // is itself a result. See gofractally/psibase#2416.
   struct HandleUserDrive : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"hdl-udrv"};
      // deliberately NOT privileged

      void variantGlobal();
      void variantPass();
      void controlFresh();
   };
   PSIO_REFLECT(HandleUserDrive, method(variantGlobal), method(variantPass), method(controlFresh))
}  // namespace TestService
