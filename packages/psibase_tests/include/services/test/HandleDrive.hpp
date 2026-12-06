#pragma once

#include <cstdint>
#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

namespace TestService
{
   // A privileged service that drives HandleKeep through two run modes in one
   // transaction: it opens a writeOnly handle in callback mode, then tries to
   // write through it in rpc mode.
   struct HandleDrive : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"hdl-drive"};
      static constexpr auto flags   = psibase::CodeRow::isPrivileged;

      // Open-and-keep in callback mode, then write through the kept global
      // handle in rpc mode.
      void variantGlobal();

      // Open in callback mode, carry the handle number back here, then hand
      // it to HandleKeep to write through in rpc mode.
      void variantPass();

      // A fresh writeOnly open-for-write in rpc mode (control: must fail).
      void controlFresh();
   };
   PSIO_REFLECT(HandleDrive,
                method(variantGlobal),
                method(variantPass),
                method(controlFresh))
}  // namespace TestService
