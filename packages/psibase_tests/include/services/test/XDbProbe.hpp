#pragma once

#include <optional>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/nativeTables.hpp>
#include <string>

namespace TestService
{
   struct XDbProbeRow
   {
      std::string key;
   };
   PSIO_REFLECT(XDbProbeRow, key)
   using XDbProbeTable = psibase::Table<XDbProbeRow, &XDbProbeRow::key>;

   // What the db service for node-local tables (x-db) allows a service,
   // asked at chosen moments (gofractally/psibase#2402). The same code is
   // installed under several accounts: one that the chain marks privileged,
   // one that is a privileged local service.
   struct XDbProbe : psibase::Service
   {
      using Tables                = psibase::SubjectiveTables<XDbProbeTable>;
      static constexpr auto flags =
          psibase::CodeRow::isPrivileged | psibase::CodeRow::allowSubjectiveMode;

      // What is left when the privilege is taken away: the probe still
      // calls itself in subjective mode (gofractally/psibase#2416).
      static constexpr auto unprivileged = psibase::CodeRow::allowSubjectiveMode;

      // Opens this service's node-local table to write. Writes nothing.
      void openWrite();
      // Opens the node-local native tables to read.
      void openNative();
      // Writes a node-local code row. For a privileged local service.
      void install(psibase::CodeRow row);
      // In one request: openWrite, then has `installer` install `row`, then openNative.
      void writeInstallNative(psibase::AccountNumber installer, psibase::CodeRow row);

      // POST /write: openWrite; POST /native: openNative;
      // POST /: the body is the packed arguments of writeInstallNative
      std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest req);
   };
   PSIO_REFLECT(XDbProbe,
                method(openWrite),
                method(openNative),
                method(install, row),
                method(writeInstallNative, installer, row),
                method(serveSys, req))
}  // namespace TestService
