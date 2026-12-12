// A measurement (mails 0263, 0264, 0272, cut down by 0274), not a rule and
// not for landing: what a walk over a table, a point read and a call between
// two services cost today, through the SDK, in the tester. Hidden cases:
//   psitest psibase-tests.wasm "[bench-base]"      walks and point reads, 100 and 10,000 rows
//   psitest psibase-tests.wasm "[bench-calls]"     one call, by its parts
//   psitest psibase-tests.wasm "[bench-instance]"  the first call of a transaction
//   psitest psibase-tests.wasm "[bench-million]"   1,000,000 rows
//   psitest psibase-tests.wasm "[bench-transfer]"  the calls of one token transfer
// Each line of output beginning with BASE is one result. PSITEST_TRACE=0 is
// how a node on a live chain runs; without it every call leaves a trace.
#include <services/test/Bench.hpp>

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/user/Tokens.hpp>

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <string>
#include <vector>

using namespace psibase;
using namespace TestService;
using namespace UserService;

namespace
{
   using Clock = std::chrono::steady_clock;
   constexpr int runs = 7;

   struct Spread
   {
      double median, low, high;
   };
   Spread spread(std::vector<double> v)
   {
      std::sort(v.begin(), v.end());
      return {v[v.size() / 2], v.front(), v.back()};
   }

   // The time of one transaction holding one action, a new block each time
   // (the same transaction twice in a block is a duplicate)
   template <typename F>
   double once(DefaultTestChain& t, F&& push)
   {
      t.startBlock();
      const auto start = Clock::now();
      push();
      const auto end = Clock::now();
      return std::chrono::duration<double, std::nano>(end - start).count();
   }

   struct Fixture
   {
      DefaultTestChain t;
      Spread           empty{};
      bool             traced = false;
      auto             a() { return t.from(Bench::service).to<Bench>(); }
      Fixture()
      {
         t.addService(Bench::service, "Bench.wasm");
         t.addService(Bench::other, "Bench.wasm");
         t.addService(Bench::nobody, "BenchNull.wasm");
         std::vector<double> v;
         for (int i = 0; i < 2 * runs + 1; ++i)
            v.push_back(once(t, [&] {
               auto result = a().nothing();
               REQUIRE(result.succeeded());
               // (with a trace, transact's calls are in it)
               traced = !result.trace().actionTraces.at(0).innerTraces.empty();
            }));
         empty = spread(v);
         std::printf("BASE what=transaction-with-an-empty-action trace=%s median_ns=%.0f low_ns=%.0f "
                     "high_ns=%.0f\n",
                     traced ? "kept" : "none", empty.median, empty.low, empty.high);
      }
      void fill(std::uint8_t table, std::uint32_t rows)
      {
         // (a service's memory is never given back within an action, and
         // an instance has 32 MiB)
         const std::uint32_t batch = table == Bench::value4096 ? 3'000 : 20'000;
         for (std::uint32_t first = 0; first < rows; first += batch)
         {
            REQUIRE(a().fill(table, first, std::min(batch, rows - first)).succeeded());
            t.startBlock();
         }
         const auto sizes = a().sizes(table).returnVal();
         std::printf("BASE what=table table=%u rows=%u key_bytes=%u passed_at_each_call=%u "
                     "value_bytes=%u\n",
                     unsigned(table), unsigned(rows), unsigned(sizes >> 48),
                     unsigned((sizes >> 32) & 0xffff), unsigned(sizes & 0xffffffffu));
         std::fflush(stdout);
      }

      // `units` of work in the action that push() runs: ns for each, less
      // what a transaction with an empty action takes
      template <typename F>
      void measure(const std::string& what, std::uint64_t units, F&& push)
      {
         std::vector<double> each;
         once(t, push);  // (the first use is not timed)
         for (int i = 0; i < runs; ++i)
            each.push_back((once(t, push) - empty.median) / static_cast<double>(units));
         const auto s = spread(each);
         std::printf("BASE %s units=%llu ns_each=%.1f low=%.1f high=%.1f\n", what.c_str(),
                     static_cast<unsigned long long>(units), s.median, s.low, s.high);
         std::fflush(stdout);
      }

      // `repeat` walks of `limit` rows each (0: of the whole table)
      void walks(std::uint8_t table, std::uint32_t rows, std::uint32_t repeat, std::uint32_t limit)
      {
         const auto tag = " table=" + std::to_string(table) + " rows=" + std::to_string(rows) +
                          " repeat=" + std::to_string(repeat) + " limit=" + std::to_string(limit);
         const auto units = std::uint64_t{limit ? limit : rows} * repeat;
         measure("what=walk-row-read" + tag, units,
                 [&] { REQUIRE(a().walk(table, repeat, limit).returnVal() == units); });
         measure("what=walk-step-only" + tag, units,
                 [&] { REQUIRE(a().steps(table, repeat, limit).returnVal() == units); });
      }
      // `count` reads scattered over a table of `rows` rows, each of `value` bytes
      void reads(std::uint8_t table, std::uint32_t rows, std::uint32_t count, std::uint32_t value)
      {
         measure("what=point-read table=" + std::to_string(table) + " rows=" + std::to_string(rows),
                 count,
                 [&] { REQUIRE(a().gets(table, rows, count).returnVal() == std::uint64_t{count} * value); });
      }
      // How many times one action can do it: nothing a service allocates is
      // given back within an action, in the caller or in the callee, and
      // each has 32 MiB.
      static std::uint32_t times(std::uint32_t most, std::uint32_t args, std::uint32_t ret)
      {
         const std::uint32_t each = 2 * (args + 64) + 2 * (ret + 32) + 64;
         return std::min(most, (20u << 20) / each);
      }
      void calls(AccountNumber callee,
                 std::uint8_t  mode,
                 std::uint32_t n,
                 std::uint32_t args,
                 std::uint32_t ret)
      {
         static const char* name[] = {"pack-only", "call-only", "call-and-fetch",
                                      "actor",     "crossing",  "callee-work"};
         measure(std::string("what=call callee=") + callee.str() + " mode=" + name[mode] +
                     " args=" + std::to_string(args) + " ret=" + std::to_string(ret),
                 n, [&] { REQUIRE(a().calls(callee, mode, n, args, ret).succeeded()); });
      }
   };

   void tree(const ActionTrace& a, int depth, std::string& out, int& calls)
   {
      ++calls;
      out += std::string(4 + 2 * depth, ' ') + a.action.service.str() + "::" + a.action.method.str() +
             " (by " + a.action.sender.str() + ", " + std::to_string(a.action.rawData.size()) +
             " bytes of arguments, " + std::to_string(a.rawRetval.size()) + " returned)";
      if (a.action.service == AccountNumber{"db"})
      {
         // which table: the arguments of the open, in hex
         static const char digits[] = "0123456789abcdef";
         out += " ";
         for (unsigned char c : a.action.rawData)
         {
            out += digits[c >> 4];
            out += digits[c & 15];
         }
      }
      out += "\n";
      for (const auto& inner : a.innerTraces)
         if (auto* next = std::get_if<ActionTrace>(&inner.inner))
            tree(*next, depth + 1, out, calls);
   }
}  // namespace

TEST_CASE("bench: a walk and a point read as they are", "[.][bench-base]")
{
   Fixture f;
   // (each read costs the row's bytes of the instance's memory for good:
   // 200,000 rows of 64 bytes are read in one action, not 1,000,000)
   const std::uint32_t most = 200'000;
   for (std::uint32_t rows : {100u, 10'000u})
   {
      // (the tables are filled to the larger size after the smaller was measured)
      f.fill(Bench::shortKeys, rows);
      f.fill(Bench::longKeys, rows);
      f.walks(Bench::shortKeys, rows, most / rows, 0);
      f.walks(Bench::longKeys, rows, most / rows, 0);
      f.reads(Bench::shortKeys, rows, most, 64);
   }
   f.fill(Bench::value64, 10'000);
   f.reads(Bench::value64, 10'000, 100'000, 64 - 12);
   f.fill(Bench::value512, 10'000);
   f.reads(Bench::value512, 10'000, 15'000, 512 - 12);
   f.fill(Bench::value4096, 10'000);
   f.reads(Bench::value4096, 10'000, 2'000, 4096 - 12);
}

TEST_CASE("bench: a call between two services as it is", "[.][bench-calls]")
{
   Fixture f;
   f.calls(Bench::other, Bench::crossing, 1'000'000, 0, 0);
   for (std::uint32_t args : {16u, 128u, 1024u})
   {
      // A callee that does nothing: entering and leaving an instance
      f.calls(Bench::nobody, Bench::callOnly, 20'000, args, 0);
      for (std::uint32_t ret : {8u, 128u})
         for (std::uint8_t mode : {Bench::packOnly, Bench::calleeWork, Bench::callOnly,
                                   Bench::callAndFetch, Bench::actor})
         {
            const bool inside = mode == Bench::packOnly || mode == Bench::calleeWork;
            f.calls(Bench::other, mode, Fixture::times(inside ? 100'000 : 20'000, args, ret), args, ret);
         }
   }
}

TEST_CASE("bench: the first call of a service in a transaction", "[.][bench-instance]")
{
   // An instance lasts for one transaction: the first call of a service makes
   // it. One call in each transaction, many transactions.
   Fixture f;
   for (auto callee : {Bench::nobody, Bench::other})
   {
      std::vector<double> each;
      for (int i = 0; i < 3000; ++i)
         each.push_back(
             once(f.t, [&] {
                REQUIRE(f.a().calls(callee, Bench::callOnly, 1, 16, 8).succeeded());
             }) -
             f.empty.median);
      const auto s = spread(each);
      std::printf("BASE what=transaction-with-one-call callee=%s over_empty_ns=%.0f low=%.0f "
                  "high=%.0f\n",
                  callee.str().c_str(), s.median, s.low, s.high);
   }
}

TEST_CASE("bench: a walk over a million rows as it is", "[.][bench-million]")
{
   Fixture             f;
   const std::uint32_t rows = 1'000'000;
   for (std::uint8_t table : {Bench::shortKeys, Bench::longKeys})
   {
      f.fill(table, rows);
      // The whole table in one action, without reading the rows
      const auto tag = " table=" + std::to_string(table) + " rows=1000000 repeat=1 limit=0";
      f.measure("what=walk-step-only" + tag, rows,
                [&] { REQUIRE(f.a().steps(table, 1, 0).returnVal() == rows); });
      // Reading each row, one action cannot walk it all
      auto whole = f.a().walk(table, 1, 0);
      std::printf("BASE what=walk-row-read%s result=%s\n", tag.c_str(),
                  whole.trace().error ? whole.trace().error->c_str() : "done");
      f.walks(table, rows, 1, 200'000);
   }
   f.reads(Bench::shortKeys, rows, 200'000, 64);
}

TEST_CASE("bench: the calls of one token transfer", "[.][bench-transfer]")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));
   auto             bob   = t.from(t.addAccount("bob"_a));
   auto             a     = alice.to<Tokens>();
   std::uint32_t    token = a.create(Precision{4}, Quantity{10'000'000'000'000u}).returnVal();
   REQUIRE(a.mint(token, Quantity{1'000'000'000'000u}, psibase::Memo{"supply"}).succeeded());
   REQUIRE(bob.to<Tokens>().accept(token).succeeded());
   REQUIRE(bob.to<Tokens>().setState(token, std::uint8_t{1}).succeeded());
   for (const char* memo : {"first", "second"})
   {
      t.startBlock();
      auto trace = t.pushTransaction(t.makeTransaction(
          {Action{.sender  = alice.id,
                  .service = Tokens::service,
                  .method  = "transfer"_m,
                  .rawData = psio::to_pssz(std::tuple(
                      token, TokensAddress::own(alice.id), TokensAddress::own(bob.id),
                      Quantity{std::uint64_t{1}}, psibase::Memo{memo}, std::vector<std::uint8_t>{},
                      std::uint8_t{0}, std::uint8_t{0}))}}));
      REQUIRE(trace.error == std::nullopt);
      std::string out;
      int         calls = 0;
      for (const auto& top : trace.actionTraces)
         tree(top, 0, out, calls);
      std::printf("BASE what=transfer-calls transfer=%s actions_run=%d (the first is the node's call "
                  "of transact)\n%s",
                  memo, calls, out.c_str());
      std::fflush(stdout);
   }
}
