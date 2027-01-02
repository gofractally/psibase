// A reproduction, not a rule yet: what the search for the first (or last) row
// of a table costs when the rows it would have come to were removed earlier
// in the same BLOCK: rows of its own table, of the table after it, or of the
// service after it; rows that were in the tree, or put in the same block.
//
// A block's writes to the chain's databases are kept aside in one set of
// changes for the whole block (DatabaseImpl::pending, usePsitri.cpp), and a
// search reads them merged over the tree (psitri::merged_cursor). A row
// removed in the block is still in the tree, with a removal in the changes:
// the merged cursor steps over every such row before it comes to one that is
// left (merged_cursor::settle_forward / settle_backward). So the search costs
// in proportion to the rows removed in front of it, whichever transaction of
// the block removed them; the next block starts from the tree again.
//
// The test checks what each search finds and PRINTS what it took. Nothing is
// asserted of the times. They are printed to stderr: what a test writes to
// stdout is part of its report, and the reports of the two testers are
// compared (rust/node/psitest/compare.py); a time is another number in every
// run.
#include <services/test/RemovedRows.hpp>

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/SetCode.hpp>

#include <cstdio>
#include <string>
#include <vector>

using namespace psibase;
using namespace SystemService;
using namespace TestService;

namespace
{
   // Rows in every table, and how often a search is repeated for its time
   constexpr std::uint32_t rows  = 11'000;
   constexpr std::uint32_t times = 50;

   enum class When
   {
      sameTransaction,
      sameBlock,
      earlierBlock,
   };
   const char* name(When when)
   {
      switch (when)
      {
         case When::sameTransaction: return "the same transaction";
         case When::sameBlock:       return "an earlier transaction of the block";
         default:                    return "an earlier block";
      }
   }
   const char* name(std::uint8_t how)
   {
      switch (how)
      {
         case RemovedRows::greaterEqual: return "kvGreaterEqual";
         case RemovedRows::max:          return "kvMax";
         default:                        return "kvLessThan";
      }
   }
}  // namespace

TEST_CASE("removed rows: a search steps over the rows removed earlier in its block",
          "[removed-rows]")
{
   DefaultTestChain t;
   t.addService<RemovedRows>("RemovedRows.wasm");
   auto service = t.from(RemovedRows::service).to<RemovedRows>();

   // Every measurement has two tables of its own, next to each other, with
   // empty tables around them: `table` is the one searched, `above` the one
   // whose keys follow it.
   std::uint8_t next  = 2;
   auto         tables = [&]
   {
      const std::uint8_t table = next;
      next += 4;
      for (std::uint8_t i : {table, static_cast<std::uint8_t>(table + 1)})
         for (std::uint32_t first = 0; first < rows; first += 5'500)
            expect(service.fill(i, first, 5'500).trace());
      return table;
   };

   // Removes [first, first + k) of `from` and then searches `table`, the
   // removal being where `when` says. The time of one search, in ns.
   auto measure = [&](When when, std::uint8_t from, std::uint32_t first, std::uint32_t k,
                      std::uint8_t table, std::uint8_t how, std::uint32_t expected)
   {
      RemovedRows::Timed got;
      t.finishBlock();
      t.setAutoBlockStart(false);
      t.startBlock();
      if (when == When::sameTransaction)
         got = service.removeAndSearch(from, first, k, table, how, times).returnVal();
      else
      {
         expect(service.remove(from, first, k).trace());
         if (when == When::earlierBlock)
         {
            t.finishBlock();
            t.startBlock();
         }
         got = service.search(table, how, times).returnVal();
      }
      t.finishBlock();
      t.setAutoBlockStart(true);
      INFO(name(how) << ", " << k << " rows removed in " << name(when));
      CHECK(got.found == expected);
      return static_cast<double>(got.ns) / times;
   };

   const std::vector<std::uint32_t> removed{0, 100, 1'000, 10'000};
   auto line = [&](const std::string& what, const std::vector<double>& ns)
   {
      std::fprintf(stderr, "%-88s", what.c_str());
      for (double v : ns)
         std::fprintf(stderr, " %10.0f", v);
      // per removed row, by the largest removal against none
      std::fprintf(stderr, "   %6.1f\n", (ns.back() - ns.front()) / removed.back());
   };
   std::fprintf(stderr,
                "\nns for one search, after k rows in front of it were removed;"
                " last column: ns per removed row\n");
   std::fprintf(stderr, "%-88s %10s %10s %10s %10s\n", "k =", "0", "100", "1000", "10000");

   // The first row from the bottom, the first k rows removed; the last row
   // from the top, by either call, the last k rows removed
   for (std::uint8_t how : {RemovedRows::greaterEqual, RemovedRows::max, RemovedRows::lessThan})
      for (When when : {When::sameTransaction, When::sameBlock, When::earlierBlock})
      {
         std::vector<double> ns;
         for (std::uint32_t k : removed)
         {
            const auto table = tables();
            if (how == RemovedRows::greaterEqual)
               ns.push_back(measure(when, table, 0, k, table, how, k));
            else
               ns.push_back(measure(when, table, rows - k, k, table, how, rows - k - 1));
         }
         line(std::string(name(how)) + ", removed in " + name(when), ns);
      }

   // The last row of a table whose own rows are all there, when the FIRST k
   // rows of the table above it were removed: a search from the top begins
   // with the first key past the prefix, which is one of those.
   for (std::uint8_t how : {RemovedRows::max, RemovedRows::lessThan})
   {
      std::vector<double> ns;
      for (std::uint32_t k : removed)
      {
         const auto table = tables();
         ns.push_back(measure(When::sameTransaction, static_cast<std::uint8_t>(table + 1), 0, k,
                              table, how, rows - 1));
      }
      line(std::string(name(how)) + ", the table ABOVE lost its first k rows in the transaction",
           ns);
   }

   // Rows that were never in the tree: put and removed in the block. The
   // search of the table they were in finds nothing, and steps over each.
   auto user = [&](AccountNumber account)
   { return TestChain::ServiceUser<RemovedRows>(t, account, account, {}); };
   auto fillRows = [&](AccountNumber account, std::uint8_t table, std::uint32_t count)
   {
      for (std::uint32_t first = 0; first < count; first += 5'500)
         expect(user(account).fill(table, first, std::min(count - first, 5'500u)).trace());
   };
   // A search by `searcher` at the end of a block that began with `earlier`
   auto after = [&](auto&& earlier, AccountNumber searcher, std::uint8_t table, std::uint8_t how,
                    std::uint32_t expected, std::uint32_t k)
   {
      t.finishBlock();
      t.setAutoBlockStart(false);
      t.startBlock();
      earlier();
      const auto got = user(searcher).search(table, how, times).returnVal();
      t.finishBlock();
      t.setAutoBlockStart(true);
      INFO(name(how) << " by " << searcher.str() << ", k = " << k);
      CHECK(got.found == expected);
      return static_cast<double>(got.ns) / times;
   };
   {
      std::vector<double> ns;
      for (std::uint32_t k : removed)
      {
         const std::uint8_t table = next;
         next += 4;
         ns.push_back(after(
             [&]
             {
                fillRows(RemovedRows::service, table, k);
                expect(service.remove(table, 0, k).trace());
             },
             RemovedRows::service, table, RemovedRows::greaterEqual, RemovedRows::noRow, k));
      }
      line("kvGreaterEqual, a table whose k rows were put AND removed in the block (finds nothing)",
           ns);
   }

   // Another service's removed rows. The rows of a sub-account's service
   // follow those of its primary account with nothing between, so the
   // searches of the primary's last table, and of an empty table after it,
   // come to them. (Set up by hand: this base's addService cannot make a
   // sub-account.)
   const AccountNumber neighbour{RemovedRows::service, 1};
   expect(t.from(RemovedRows::service)
              .to<Accounts>()
              .newAccount(neighbour, AuthAny::service, NewAccountMode::requireNew)
              .trace());
   const auto stated = notCompressed(readWholeFile("RemovedRows.wasm"));
   expect(t.pushTransaction(t.makeTransaction(
       {transactor<SetCode>{neighbour.base(), SetCode::service}.setCode(
            neighbour, 0, 0, stated.inflatedSize, stated.code),
        transactor<SetCode>{SetCode::service, SetCode::service}.setFlags(
            neighbour, RemovedRows::serviceFlags)})));

   const std::uint8_t last = 0xf0, empty = 0xf1;
   fillRows(RemovedRows::service, last, rows);
   // Each of the neighbour's tables is below the ones it has used: what was
   // left in those stops the search
   std::uint8_t theirs = 0xf0;
   {
      std::vector<double> ns;
      for (std::uint32_t k : removed)
      {
         const std::uint8_t table = --theirs;
         fillRows(neighbour, table, rows);
         ns.push_back(after([&] { expect(user(neighbour).remove(table, 0, k).trace()); },
                            RemovedRows::service, last, RemovedRows::max, rows - 1, k));
      }
      line("kvMax of a service's last table, the NEXT SERVICE removed its first k rows", ns);
   }
   for (std::uint8_t how : {RemovedRows::max, RemovedRows::greaterEqual})
   {
      std::vector<double> ns;
      for (std::uint32_t k : removed)
      {
         const std::uint8_t table = --theirs;
         ns.push_back(after(
             [&]
             {
                fillRows(neighbour, table, k);
                expect(user(neighbour).remove(table, 0, k).trace());
             },
             RemovedRows::service, how == RemovedRows::max ? last : empty, how,
             how == RemovedRows::max ? rows - 1 : RemovedRows::noRow, k));
      }
      line(how == RemovedRows::max
               ? "kvMax of a service's last table, the next service put AND removed k rows"
               : "kvGreaterEqual of an empty table, the next service put AND removed k rows",
           ns);
   }

   // A table that lost nothing, searched in a block in which ANOTHER table of
   // the service lost its first k rows and was searched: what the search of
   // the other table left to be remembered is looked at by this one.
   for (std::uint8_t how : {RemovedRows::greaterEqual, RemovedRows::max})
   {
      std::vector<double> ns;
      for (std::uint32_t k : removed)
      {
         const auto other = tables();
         const auto table = tables();
         ns.push_back(after(
             [&]
             {
                const auto got =
                    service.removeAndSearch(other, 0, k, other, RemovedRows::greaterEqual, 2)
                        .returnVal();
                CHECK(got.found == k);
             },
             RemovedRows::service, table, how, how == RemovedRows::max ? rows - 1 : 0, k));
      }
      line(std::string(name(how)) + ", nothing removed here; ANOTHER table lost k and was searched",
           ns);
   }

   // Taking from one end n times in one block: each take is the search for
   // the first (or last) row and its removal, so the n-th steps over n - 1
   // removals. In one transaction, and each take in a transaction of its own.
   const std::vector<std::uint32_t> takes{100, 1'000, 10'000};
   std::fprintf(stderr,
                "\nns for one take (the search for the row at one end, and its removal),"
                " n takes in ONE block\n");
   std::fprintf(stderr, "%-88s %10s %10s %10s\n", "n =", "100", "1000", "10000");
   for (bool each : {false, true})
      for (std::uint8_t how : {RemovedRows::greaterEqual, RemovedRows::max})
      {
         std::fprintf(
             stderr, "%-88s",
             (std::string(how == RemovedRows::greaterEqual ? "the first row (kvGreaterEqual)"
                                                           : "the last row (kvMax)") +
              (each ? ", each take its own transaction" : ", one transaction"))
                 .c_str());
         for (std::uint32_t n : takes)
         {
            const auto    table = tables();
            std::uint64_t ns    = 0;
            std::uint32_t found = RemovedRows::noRow;
            t.finishBlock();
            t.setAutoBlockStart(false);
            t.startBlock();
            for (std::uint32_t i = 0; i != (each ? n : 1); ++i)
            {
               const auto got = service.take(table, how, each ? 1 : n, i).returnVal();
               ns += got.ns;
               found = got.found;
            }
            t.finishBlock();
            t.setAutoBlockStart(true);
            INFO(name(how) << ", " << n << " takes" << (each ? ", each a transaction" : ""));
            CHECK(found == (how == RemovedRows::greaterEqual ? n - 1 : rows - n));
            std::fprintf(stderr, " %10.0f", static_cast<double>(ns) / n);
         }
         std::fprintf(stderr, "\n");
      }
   std::fflush(stdout);
}
