#include <services/test/RemovedRows.hpp>

#include <psibase/Table.hpp>
#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>
#include <psio/key.hpp>

#include <chrono>
#include <vector>

using namespace psibase;
using namespace TestService;

namespace
{
   // A table's prefix under the service's own: one byte
   std::vector<char> tableKey(std::uint8_t table)
   {
      return {static_cast<char>(table)};
   }
   std::vector<char> rowKey(std::uint8_t table, std::uint32_t row)
   {
      return {static_cast<char>(table), static_cast<char>(row >> 24), static_cast<char>(row >> 16),
              static_cast<char>(row >> 8), static_cast<char>(row)};
   }
   // The service's own rows, opened as its tables are
   UniqueKvHandle ownRows(KvMode mode)
   {
      return proxyKvOpen(DbId::service, psio::encode(psio::key{}, getReceiver()), mode);
   }
   const char rowValue[8] = {'a', ' ', 'r', 'o', 'w', '.', '.', '.'};
}  // namespace

void RemovedRows::fill(std::uint8_t table, std::uint32_t first, std::uint32_t count)
{
   auto db = ownRows(KvMode::readWrite);
   for (std::uint32_t row = first; row != first + count; ++row)
      kvPutRaw(db, rowKey(table, row), rowValue);
}

void RemovedRows::remove(std::uint8_t table, std::uint32_t first, std::uint32_t count)
{
   auto db = ownRows(KvMode::readWrite);
   for (std::uint32_t row = first; row != first + count; ++row)
      kvRemoveRaw(db, rowKey(table, row));
}

RemovedRows::Timed RemovedRows::search(std::uint8_t table, std::uint8_t how, std::uint32_t times)
{
   return recurse().withFlags(CallFlags::runModeRpc).timed(table, how, times);
}

RemovedRows::Timed RemovedRows::removeAndSearch(std::uint8_t  removeTable,
                                                std::uint32_t first,
                                                std::uint32_t count,
                                                std::uint8_t  table,
                                                std::uint8_t  how,
                                                std::uint32_t times)
{
   remove(removeTable, first, count);
   return search(table, how, times);
}

RemovedRows::Timed RemovedRows::timed(std::uint8_t table, std::uint8_t how, std::uint32_t times)
{
   check(getSender() == getReceiver(), "timed is called by the service itself");
   auto       db     = ownRows(KvMode::read);
   const auto prefix = tableKey(table);
   // Above every row of the table: its prefix and five bytes of ones
   auto above = prefix;
   above.insert(above.end(), 5, static_cast<char>(0xff));

   auto once = [&]
   {
      if (how == greaterEqual)
         return raw::kvGreaterEqual(db, prefix.data(), prefix.size(), prefix.size());
      else if (how == max)
         return raw::kvMax(db, prefix.data(), prefix.size());
      else
         return raw::kvLessThan(db, above.data(), above.size(), prefix.size());
   };
   const auto start = std::chrono::steady_clock::now();
   for (std::uint32_t i = 0; i != times; ++i)
      once();
   const auto end = std::chrono::steady_clock::now();

   Timed result{.ns = static_cast<std::uint64_t>(
                    std::chrono::duration_cast<std::chrono::nanoseconds>(end - start).count())};
   // Once more for what it finds: reading the clock clears the result of
   // the call before it
   if (once() != ~std::uint32_t{0})
   {
      const auto key = getKey();
      check(key.size() >= 5, "a found key is a row's");
      const auto* row = reinterpret_cast<const unsigned char*>(key.data() + key.size() - 4);
      result.found    = std::uint32_t{row[0]} << 24 | std::uint32_t{row[1]} << 16 |
                        std::uint32_t{row[2]} << 8 | std::uint32_t{row[3]};
   }
   return result;
}

RemovedRows::Timed RemovedRows::take(std::uint8_t  table,
                                     std::uint8_t  how,
                                     std::uint32_t times,
                                     std::uint32_t)
{
   auto       db     = ownRows(KvMode::readWrite);
   const auto prefix = tableKey(table);
   auto       clock  = [&] { return recurse().withFlags(CallFlags::runModeRpc).now(); };

   Timed      result;
   const auto start = clock();
   for (std::uint32_t i = 0; i != times; ++i)
   {
      const auto size = how == greaterEqual
                            ? raw::kvGreaterEqual(db, prefix.data(), prefix.size(), prefix.size())
                            : raw::kvMax(db, prefix.data(), prefix.size());
      check(size != ~std::uint32_t{0}, "there is a row to take");
      const auto key = getKey();
      check(key.size() >= 5, "a found key is a row's");
      kvRemoveRaw(db, key);
      const auto* row = reinterpret_cast<const unsigned char*>(key.data() + key.size() - 4);
      result.found    = std::uint32_t{row[0]} << 24 | std::uint32_t{row[1]} << 16 |
                        std::uint32_t{row[2]} << 8 | std::uint32_t{row[3]};
   }
   result.ns = clock() - start;
   return result;
}

std::uint64_t RemovedRows::now()
{
   check(getSender() == getReceiver(), "now is called by the service itself");
   return static_cast<std::uint64_t>(std::chrono::duration_cast<std::chrono::nanoseconds>(
                                         std::chrono::steady_clock::now().time_since_epoch())
                                         .count());
}

PSIBASE_DISPATCH(RemovedRows)
