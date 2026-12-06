#pragma once

#include <cstdint>
#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>
#include <vector>

namespace TestService
{
   // A privileged service that drives HandleKeep through two run modes in one
   // transaction: it opens a writeOnly handle in callback mode, then tries to
   // write through it in rpc mode.
   // One call of HandleDrive::sequence: `method` of `service` with the
   // packed arguments `data`, in a run mode (0: none, 1: rpc, 2: callback).
   struct ModeCall
   {
      psibase::AccountNumber service;
      psibase::MethodNumber  method;
      std::vector<char>      data;
      std::uint8_t           mode = 0;
   };
   PSIO_REFLECT(ModeCall, service, method, data, mode)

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

      // The kept handle in the mode that permits the write: opened in
      // callback mode, left alone by a call in rpc mode, written through
      // in callback mode again. The write is made.
      void variantPermitted();

      // Makes the calls in order, each in the run mode it names, as this
      // service.
      void sequence(std::vector<ModeCall> calls);
   };
   PSIO_REFLECT(HandleDrive,
                method(variantGlobal),
                method(variantPass),
                method(controlFresh),
                method(variantPermitted),
                method(sequence, calls))
}  // namespace TestService
