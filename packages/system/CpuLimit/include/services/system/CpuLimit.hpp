#pragma once

#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

#include <chrono>

namespace SystemService
{
   // The clock of a transaction's run.
   //
   // IT SETS NO LIMIT. The limit of a transaction's run is `transact`'s:
   // it arms the default with the host call, takes another from the
   // answer of the billing service to `startTransaction`, and from that
   // service's call back (`Transact::setTransactionLimits`) while the
   // transaction's actions run. The action `setCpuLimit` this service
   // had, a second way to the same setting which the billing service
   // could take at any time, is gone (gofractally/psibase#3478).
   class CpuLimit : public psibase::Service
   {
     public:
      static constexpr auto service = psibase::AccountNumber("cpu-limit");
      // Called in subjective mode (CallFlags::runModeRpc) by transact:
      // the clock is not objective.
      static constexpr auto serviceFlags =
          psibase::CodeRow::isPrivileged | psibase::CodeRow::allowSubjectiveMode;

      std::chrono::nanoseconds getCpuTime();
   };
   PSIO_REFLECT(CpuLimit, method(getCpuTime))
   PSIBASE_REFLECT_TABLES(CpuLimit)
}  // namespace SystemService
