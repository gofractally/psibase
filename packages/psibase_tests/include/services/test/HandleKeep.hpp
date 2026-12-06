#pragma once

#include <cstdint>
#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

namespace TestService
{
   // A privileged service that opens a writeOnly-database handle for writing
   // while it is run in callback mode (allowed, because that mode is sync),
   // keeps the raw handle number without closing it, and later tries to write
   // through the kept handle while it is run in rpc mode (async). The designed
   // behaviour is that an async write is refused, as a fresh open-for-write in
   // rpc mode is refused. This service lets a test show whether a kept handle
   // bypasses that rule (gofractally/psibase host-side check only at open).
   struct HandleKeep : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"hdl-keep"};
      // It is called in both run modes, which its code row must allow.
      static constexpr auto flags = psibase::CodeRow::isPrivileged |
                                    psibase::CodeRow::allowSubjectiveMode |
                                    psibase::CodeRow::allowCallbackMode;

      // Run in callback mode: open writeOnly for write, keep the handle in a
      // global without closing it, and return the raw handle number.
      std::uint32_t openForWrite();

      // Run in rpc mode: write through the handle kept in the global (the
      // same alternate instance is expected to be reused across run modes).
      void putKept();

      // Run in rpc mode: write through a handle number handed in by the
      // caller (shows whether a handle is reachable across instances).
      void putHandle(std::uint32_t handle);

      // Run in callback mode: write through the handle kept in the global.
      // The mode permits it, so the write is made.
      void putKeptCallback();

      // Run in callback mode: open writeOnly for write, derive a second
      // handle from it (kvOpenAt), close the first and keep the derived one.
      std::uint32_t openDerived();

      // Remove the row through the kept handle.
      void removeKept();

      // Open writeOnly (for write, or to read) and call `peer`, which runs
      // this same code under another account, with the handle exported:
      // a plain call, in whatever run mode this one is in.
      void exportTo(psibase::AccountNumber peer, bool write, bool use);

      // Import the handle the caller exported and keep it; if `use`, write
      // (or read) a row through it at once.
      void importKept(bool write, bool use);

      // Does nothing: a call in a mode in which the kept handle may not
      // write leaves the handle as it was.
      void idle();

      // Run in rpc mode: a fresh open-for-write of writeOnly. The control:
      // this must fail with "database cannot be written in async context".
      void freshOpenWrite();
   };
   PSIO_REFLECT(HandleKeep,
                method(openForWrite),
                method(putKept),
                method(putKeptCallback),
                method(idle),
                method(openDerived),
                method(removeKept),
                method(exportTo, peer, write, use),
                method(importKept, write, use),
                method(putHandle, handle),
                method(freshOpenWrite))
}  // namespace TestService
