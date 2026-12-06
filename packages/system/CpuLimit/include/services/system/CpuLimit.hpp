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
      // Called in subjective mode (CallFlags::runModeRpc) by transact and
      // virtual-server: the clock is not objective.
      static constexpr auto serviceFlags =
          psibase::CodeRow::isPrivileged | psibase::CodeRow::allowSubjectiveMode;

      std::chrono::nanoseconds getCpuTime();
      void                     setCpuLimit(std::optional<uint64_t> limit_ns);
   };
   PSIO_REFLECT(CpuLimit, method(getCpuTime), method(setCpuLimit, limit_ns))
   PSIBASE_REFLECT_TABLES(CpuLimit)
}  // namespace SystemService
