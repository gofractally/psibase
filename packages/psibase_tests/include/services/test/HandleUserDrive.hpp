#pragma once

#include <cstdint>
#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

namespace TestService
{
   // An UNPRIVILEGED driver (no CodeRow::isPrivileged, no flag of its own).
   // It drives HandleUser through two run modes in one transaction. Whether
   // such a call is made is decided by the code row of the service called:
   // with HandleUser::flags there the calls are made, without them they are
   // refused here. See gofractally/psibase#2416.
   struct HandleUserDrive : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"hdl-udrv"};
      // deliberately NOT privileged

      void variantGlobal();
      void variantPass();
      void controlFresh();

      // The kept handle in the mode that permits the write: opened in
      // callback mode, left alone by a call in rpc mode, written through
      // in callback mode again. The write is made.
      void variantPermitted();
   };
   PSIO_REFLECT(HandleUserDrive, method(variantGlobal), method(variantPass), method(controlFresh),
                method(variantPermitted))
}  // namespace TestService
