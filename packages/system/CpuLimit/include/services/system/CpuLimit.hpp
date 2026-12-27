#pragma once

#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

#include <chrono>

namespace SystemService
{
   // This service limits CPU consumption during a transaction.
   class CpuLimit : public psibase::Service
   {
     public:
      static constexpr auto service      = psibase::AccountNumber("cpu-limit");
      // Called in subjective mode (CallFlags::runModeRpc) by transact (the
      // clock) and by the billing service (the limit): the clock is not
      // objective.
      static constexpr auto serviceFlags =
          psibase::CodeRow::isPrivileged | psibase::CodeRow::allowSubjectiveMode;

      std::chrono::nanoseconds getCpuTime();
      // A limit for the run of the transaction, in nanoseconds, or none
      // (nothing is done). Taken from the service that bills (the one
      // `Transact::setBillingService` named), which so sets another limit
      // than the default run limit `transact` armed for the transaction,
      // and from nobody else (gofractally/psibase#3471). The limit acts
      // only where a block is being produced.
      void setCpuLimit(std::optional<uint64_t> limit_ns);
   };
   PSIO_REFLECT(CpuLimit, method(getCpuTime), method(setCpuLimit, limit_ns))
   PSIBASE_REFLECT_TABLES(CpuLimit)
}  // namespace SystemService
