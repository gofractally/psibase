#include <psibase/Service.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>

#include <chrono>

// This is a replacement for CpuLimit that always returns a fixed value
// to make tests deterministic
class MockCpuLimit : public psibase::Service
{
  public:
   static constexpr auto service      = psibase::AccountNumber("cpu-limit");
   static constexpr auto serviceFlags =
       psibase::CodeRow::isPrivileged | psibase::CodeRow::allowSubjectiveMode;

   std::chrono::nanoseconds getCpuTime() { return std::chrono::microseconds(100); }
};
PSIO_REFLECT(MockCpuLimit, method(getCpuTime))
PSIBASE_REFLECT_TABLES(MockCpuLimit)

PSIBASE_DISPATCH(MockCpuLimit)
