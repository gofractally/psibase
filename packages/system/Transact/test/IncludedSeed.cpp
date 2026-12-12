#include <psibase/Service.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <services/system/Transact.hpp>

using namespace psibase;
using namespace SystemService;

// What a test cannot arrange by sending transactions (the tester writes no
// row of a chain while a block is being built): the chain's largest value,
// and a row of transact's table of applied transactions as another
// transaction would have left it. Privileged (CodeRow::isPrivileged), as
// the test makes it.
struct IncludedSeed : Service
{
   // Sets ConfigRow::maxValueSize
   void setMaxValue(std::uint32_t size)
   {
      auto table  = Native::tables(KvMode::readWrite).open<ConfigTable>();
      auto config = table.get({}).value_or(ConfigRow{});
      config.maxValueSize = size;
      table.put(config);
   }
   // Writes a row of the applied transactions
   void putRow(IncludedTrx row)
   {
      // (Another service's rows: opened by the node itself, which it does
      // for a privileged service. Table 3 of transact's.)
      auto base = kvOpen(DbId::service, std::span<const char>{}, KvMode::readWrite);
      {
         IncludedTrxTable table{base, psibase::tablePrefix(Transact::service, 3),
                                KvMode::readWrite};
         table.put(row);
      }
      kvClose(base);
   }
};
PSIO_REFLECT(IncludedSeed, method(setMaxValue, size), method(putRow, row))

PSIBASE_DISPATCH(IncludedSeed)
