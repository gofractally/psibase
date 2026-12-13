#include "TestService.hpp"

#include <psibase/Table.hpp>
#include <psibase/dispatch.hpp>

using namespace psibase;

namespace
{
   auto openTable(std::uint16_t table)
   {
      return proxyKvOpen(DbId::service, tablePrefix(getReceiver(), table), KvMode::readWrite);
   }
}  // namespace

void TestService::put(std::uint16_t table, std::vector<char> key)
{
   kvPutRaw(openTable(table), key, std::vector<char>{});
}

void TestService::remove(std::uint16_t table, std::vector<char> key)
{
   kvRemoveRaw(openTable(table), key);
}

PSIBASE_DISPATCH(TestService)
