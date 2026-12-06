#pragma once

#include <cstdint>
#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

namespace TestService
{
   // An UNPRIVILEGED service (no CodeRow::isPrivileged). It cannot open a
   // database itself; it gets a writeOnly write handle under its own prefix
   // from the db service (SystemService::Db::open), the way an ordinary app
   // does. It keeps the raw handle open past the dispatch that obtained it
   // (not through the table library, whose per-dispatch cache would close it)
   // and tries to write through it in rpc mode. See gofractally/psibase#2416.
   struct HandleUser : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"hdl-user"};
      // deliberately NOT privileged

      // Callback mode: ask the db service for a writeOnly write handle under
      // this service's own prefix, keep it alive, return the raw number.
      std::uint32_t openForWrite();

      // Rpc mode: write through the handle kept alive from the callback call.
      void putKept();

      // Rpc mode: write through a handle number handed in by the caller.
      void putHandle(std::uint32_t handle);

      // Rpc mode: ask the db service for a fresh writeOnly write handle.
      // Control: this must fail (the open is in an async context).
      void freshOpenWrite();
   };
   PSIO_REFLECT(HandleUser,
                method(openForWrite),
                method(putKept),
                method(putHandle, handle),
                method(freshOpenWrite))
}  // namespace TestService
