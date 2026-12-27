#include <services/system/CpuLimit.hpp>

#include <time.h>
#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>

#include <services/system/Transact.hpp>

using psibase::check;

namespace SystemService
{
   namespace
   {
      // The number of a table among a service's tables
      template <typename T, typename Tables>
      struct TableNumber;
      template <typename T, psibase::DbId Db, typename... Ts>
      struct TableNumber<T, psibase::DbTables<Db, Ts...>>
          : boost::mp11::mp_find<boost::mp11::mp_list<Ts...>, T>
      {
      };

      // WHETHER `account` IS THE SERVICE THAT BILLS: the one `transact`'s
      // row names (`Transact::setBillingService`, which only `transact`'s
      // own authority calls). One row read, and no call.
      //
      // The row is `transact`'s. The db service gives a service the rows
      // of its own account only, so the node opens it: this service is
      // privileged.
      bool bills(psibase::AccountNumber account)
      {
         using namespace psibase;
         UniqueKvHandle      base{kvOpen(DbId::service, std::span<const char>{}, KvMode::read)};
         BillingServiceTable table{
             static_cast<KvHandle>(base),
             tablePrefix(Transact::service,
                         TableNumber<BillingServiceTable, Transact::Tables>::value),
             KvMode::read};
         auto billing = table.get({});
         return billing && billing->service == account;
      }
   }  // namespace

   std::chrono::nanoseconds CpuLimit::getCpuTime()
   {
      struct timespec result;
      check(::clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &result) == 0, "clock_gettime");
      return std::chrono::seconds(result.tv_sec) + std::chrono::nanoseconds(result.tv_nsec);
   }

   // A limit for the run of the transaction, or none (nothing is done).
   //
   // TAKEN FROM THE SERVICE THAT BILLS, which may set another limit than
   // the default for the transaction it is asked about, AND FROM NOBODY
   // ELSE (gofractally/psibase#3471). No billing service's name is in this
   // code: which service bills is `transact`'s row. Not from `transact`
   // either: that arms the default run limit of every transaction with
   // the host call, itself, and the limit set last holds.
   void CpuLimit::setCpuLimit(std::optional<uint64_t> limit_ns)
   {
      check(bills(psibase::getSender()), "Unauthorized call to setCpuLimit");
      if (!limit_ns.has_value())
         return;

      psibase::raw::setMaxCpuTime(*limit_ns);
   }
}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::CpuLimit)
