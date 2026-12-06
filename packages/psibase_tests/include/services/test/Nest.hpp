#pragma once

#include <cstdint>
#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <string>

namespace TestService
{
   struct NestRunsRow
   {
      std::uint32_t count;
   };
   PSIO_REFLECT(NestRunsRow, count)
   using NestRunsTable = psibase::Table<NestRunsRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(NestRunsTable)

   struct NestDepthRow
   {
      std::uint32_t n;
   };
   PSIO_REFLECT(NestDepthRow, n)
   using NestDepthTable = psibase::Table<NestDepthRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(NestDepthTable)

   // Service calls nested `n` deep: `nest(n)` calls `nest(n - 1)` in this
   // same service, down to `nest(0)`. Each call is one more ActionTrace
   // inside the caller's trace (gofractally/psibase trace depth).
   //
   // print: each level writes a line to its console first (a ConsoleTrace
   //        beside the nested ActionTrace).
   // abortAtBottom: `nest(0)` aborts with "bottom" instead of returning.
   //
   // `nest(0)` that returns adds one to the service's `runs` row: objective
   // state that says whether a transaction was applied. The result of every
   // level is the row's value before this transaction.
   //
   // width: 0 calls this same service (one instance re-entered: its own
   //        8 KiB linear-memory stack ends that after a dozen levels or so).
   //        Otherwise level n calls the account "nest" + ('a' + (n - 1) %
   //        width): the same code deployed under `width` (at most 26) names,
   //        so that the levels are spread over that many instances.
   struct Nest : psibase::Service
   {
      using Tables = psibase::ServiceTables<NestRunsTable, NestDepthTable>;
      static constexpr auto service = psibase::AccountNumber{"nest"};
      std::uint32_t         nest(std::uint32_t n,
                                 bool          print,
                                 bool          abortAtBottom,
                                 std::uint32_t width);
      // nest(n, ...) with the n that setDepth stored (0 if none): a
      // transaction whose depth is decided by state, so that the run that
      // tries it (speculative, against the head block) and the run that
      // applies it in a block can differ in depth.
      void          setDepth(std::uint32_t n);
      std::uint32_t nestStored(bool print, bool abortAtBottom, std::uint32_t width);
      // Fails with "runs=<count>" unless the `runs` row has this count: a
      // transaction whose outcome depends on whether an earlier nest(0)
      // was applied, and a way to read the count a node has.
      void requireRuns(std::uint32_t expected);
      static psibase::AccountNumber peer(std::uint32_t index)
      {
         return psibase::AccountNumber{std::string("nest") + char('a' + index)};
      }
   };
   PSIO_REFLECT(Nest, method(nest, n, print, abortAtBottom, width),
                method(setDepth, n),
                method(nestStored, print, abortAtBottom, width),
                method(requireRuns, expected))
   PSIBASE_REFLECT_TABLES(Nest, Nest::Tables)
}  // namespace TestService
