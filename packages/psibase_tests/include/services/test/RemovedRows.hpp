#pragma once

#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

#include <cstdint>

namespace TestService
{
   /// Rows under one prefix, removed from one end, and the search for the
   /// first or the last row that is left: what such a search costs when the
   /// rows it would have come to were removed earlier in the same block.
   /// (A reproduction: test_removed_rows.cpp.)
   struct RemovedRows : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"rm-rows"};
      // The searches are timed by the service itself, in rpc mode, where a
      // clock can be read
      static constexpr std::uint64_t serviceFlags = psibase::CodeRow::allowSubjectiveMode;

      /// How a table is searched
      enum How : std::uint8_t
      {
         greaterEqual = 0,  ///< kvGreaterEqual from the table's prefix: its first row
         max          = 1,  ///< kvMax of the table's prefix: its last row
         lessThan     = 2,  ///< kvLessThan from above every row: its last row
      };
      static constexpr std::uint32_t noRow = 0xffff'ffff;
      struct Timed
      {
         std::uint64_t ns    = 0;      ///< all the searches together
         std::uint32_t found = noRow;  ///< the row each of them came to
         PSIO_REFLECT(Timed, ns, found)
      };

      /// Puts rows [first, first + count) of a table. A row's key is the
      /// table's prefix and its number, big-endian.
      void fill(std::uint8_t table, std::uint32_t first, std::uint32_t count);
      /// Removes rows [first, first + count) of a table
      void remove(std::uint8_t table, std::uint32_t first, std::uint32_t count);
      /// Searches a table `times` times
      Timed search(std::uint8_t table, std::uint8_t how, std::uint32_t times);
      /// Removes rows of one table, then searches another (or the same): one
      /// action, so one transaction
      Timed removeAndSearch(std::uint8_t  removeTable,
                            std::uint32_t first,
                            std::uint32_t count,
                            std::uint8_t  table,
                            std::uint8_t  how,
                            std::uint32_t times);
      /// The searches themselves: called by the two above, in rpc mode
      Timed timed(std::uint8_t table, std::uint8_t how, std::uint32_t times);
      /// Takes a row of a table `times` times: each time the search for its
      /// first row (greaterEqual) or its last (max), and the removal of the
      /// row found. The time of all of it, and the row taken last. (`nonce`
      /// is not looked at: it tells one transaction of a block from the next.)
      Timed take(std::uint8_t table, std::uint8_t how, std::uint32_t times, std::uint32_t nonce);
      /// A clock in ns, for `take`, which cannot read one where it runs:
      /// called by it, in rpc mode
      std::uint64_t now();
   };
   PSIO_REFLECT(RemovedRows,
                method(fill, table, first, count),
                method(remove, table, first, count),
                method(search, table, how, times),
                method(removeAndSearch, removeTable, first, count, table, how, times),
                method(timed, table, how, times),
                method(take, table, how, times, nonce),
                method(now))
}  // namespace TestService
