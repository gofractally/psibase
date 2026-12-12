#pragma once

#include <psibase/Service.hpp>
#include <psibase/Table.hpp>

#include <array>
#include <cstdint>
#include <vector>

namespace TestService
{
   // 5 bytes of key after the table's prefix, 64 bytes of value
   struct BenchShort
   {
      std::uint32_t                id;
      std::uint8_t                 z;
      std::array<std::uint8_t, 58> fill;
      using Key = psibase::CompositeKey<&BenchShort::id, &BenchShort::z>;
   };
   PSIO_REFLECT(BenchShort, id, z, fill)
   using BenchShortTable = psibase::Table<BenchShort, BenchShort::Key{}>;
   PSIO_REFLECT_TYPENAME(BenchShortTable)

   // 37 bytes of key after the table's prefix, 64 bytes of value
   struct BenchLong
   {
      std::uint64_t                a;
      std::uint64_t                b;
      std::uint64_t                c;
      std::uint64_t                d;
      std::uint32_t                id;
      std::uint8_t                 z;
      std::array<std::uint8_t, 26> fill;
      using Key = psibase::CompositeKey<&BenchLong::a,
                                        &BenchLong::b,
                                        &BenchLong::c,
                                        &BenchLong::d,
                                        &BenchLong::id,
                                        &BenchLong::z>;
   };
   PSIO_REFLECT(BenchLong, a, b, c, d, id, z, fill)
   using BenchLongTable = psibase::Table<BenchLong, BenchLong::Key{}>;
   PSIO_REFLECT_TYPENAME(BenchLongTable)

   // A value of a chosen size under a 4-byte key; one table for each size
   struct BenchValue
   {
      std::uint32_t     id;
      std::vector<char> data;
   };
   PSIO_REFLECT(BenchValue, id, data)
   using BenchValue64Table   = psibase::Table<BenchValue, &BenchValue::id>;
   using BenchValue512Table  = psibase::Table<BenchValue, &BenchValue::id>;
   using BenchValue4096Table = psibase::Table<BenchValue, &BenchValue::id>;
   PSIO_REFLECT_TYPENAME(BenchValue64Table)

   /// A measurement (mails 0263, 0264, 0272, cut down by 0274), not a rule
   /// and not for landing: what a walk over a table, a point read and a
   /// call between two services cost today, through the SDK as services use
   /// it. Each action repeats its work so that one transaction is long
   /// against what a transaction costs by itself.
   struct Bench : psibase::Service
   {
      using Tables = psibase::ServiceTables<BenchShortTable,
                                            BenchLongTable,
                                            BenchValue64Table,
                                            BenchValue512Table,
                                            BenchValue4096Table>;
      static constexpr auto service = psibase::AccountNumber{"bench-a"};
      static constexpr auto other   = psibase::AccountNumber{"bench-b"};
      // BenchNull.wasm: `called` does nothing
      static constexpr auto nobody = psibase::AccountNumber{"bench-c"};

      // Which table
      static constexpr std::uint8_t shortKeys = 0;
      static constexpr std::uint8_t longKeys  = 1;
      static constexpr std::uint8_t value64   = 2;
      static constexpr std::uint8_t value512  = 3;
      static constexpr std::uint8_t value4096 = 4;

      // Rows first .. first + count - 1 of a table
      void fill(std::uint8_t table, std::uint32_t first, std::uint32_t count);
      // Row 0: key bytes as the node has them << 48 | key bytes passed at each
      // call << 32 | value bytes
      std::uint64_t sizes(std::uint8_t table);
      // `repeat` walks from the first row, each of at most `limit` rows
      // (0: the whole table), each row read: the rows seen. (Memory is
      // never given back within an action: what a walk can read is bounded.)
      std::uint64_t walk(std::uint8_t table, std::uint32_t repeat, std::uint32_t limit);
      // The same without reading the rows: the iterator's step alone
      std::uint64_t steps(std::uint8_t table, std::uint32_t repeat, std::uint32_t limit);
      // `count` point reads, the ids scattered over the first `span` rows:
      // the bytes read
      std::uint64_t gets(std::uint8_t table, std::uint32_t span, std::uint32_t count);
      // What an action costs by itself
      void nothing();

      // What the caller does `n` times
      static constexpr std::uint8_t packOnly     = 0;  // packs as an Actor does, calls nothing
      static constexpr std::uint8_t callOnly     = 1;  // raw::call with bytes packed once before
      static constexpr std::uint8_t callAndFetch = 2;  // psibase::call: and the result fetched
      static constexpr std::uint8_t actor        = 3;  // Actor<Bench>::echo: an ordinary call
      static constexpr std::uint8_t crossing     = 4;  // a host call that does next to nothing
      static constexpr std::uint8_t calleeWork   = 5;  // the callee's work between host calls
      std::uint64_t calls(psibase::AccountNumber callee,
                          std::uint8_t           mode,
                          std::uint32_t          n,
                          std::uint32_t          argBytes,
                          std::uint32_t          retBytes);
      // The callee's side: takes its arguments, answers `retBytes` bytes
      std::vector<char> echo(std::vector<char> data, std::uint32_t retBytes);
   };
   PSIO_REFLECT(Bench,
                method(fill, table, first, count),
                method(sizes, table),
                method(walk, table, repeat, limit),
                method(steps, table, repeat, limit),
                method(gets, table, span, count),
                method(nothing),
                method(calls, callee, mode, n, argBytes, retBytes),
                method(echo, data, retBytes))
   PSIBASE_REFLECT_TABLES(Bench, Bench::Tables)
}  // namespace TestService
