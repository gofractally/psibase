#include <services/user/Events.hpp>
#include <services/user/REvents.hpp>

#include <algorithm>
#include <chrono>
#include <functional>
#include <iomanip>
#include <services/system/HttpServer.hpp>
#include <services/system/Transact.hpp>
#include <services/user/Packages.hpp>
#include "TestService.hpp"

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/testerApi.hpp>

using namespace psibase;
using namespace SystemService;
using namespace UserService;

HttpRequest makeQuery(std::string_view s)
{
   return {.host        = "events.psibase.io",
           .method      = "POST",
           .target      = "/sql",
           .contentType = "application/sql",
           .body        = std::vector(s.begin(), s.end())};
}

template <typename R>
std::vector<R> query(TestChain& chain, std::string_view s)
{
   auto response = chain.http(makeQuery(s));
   INFO(static_cast<unsigned>(response.status)
        << " " << std::string(response.body.begin(), response.body.end()));
   CHECK(response.status == HttpStatus::ok);
   CHECK(response.contentType == "application/json");
   return psio::from_ijson<std::vector<R>>(response.body);
}

struct ExplainQueryPlan
{
   std::int64_t id;
   std::int64_t parent;
   std::string  detail;
};
PSIO_REFLECT(ExplainQueryPlan, id, parent, detail)

void explain(TestChain& chain, std::string_view s)
{
   auto plan = query<ExplainQueryPlan>(chain, std::string("EXPLAIN QUERY PLAN ") + std::string(s));
   std::vector<std::int64_t> stack;
   for (const auto& row : plan)
   {
      while (!stack.empty() && stack.back() != row.parent)
         stack.pop_back();
      std::cout << std::setw(stack.size() * 2) << "";
      std::cout << row.detail << std::endl;
      stack.push_back(row.id);
   }
}

template <typename T>
   requires requires { typename T::json_stream_operator; }
std::ostream& operator<<(std::ostream& os, const T& value)
{
   os << psio::to_ijson(value) << std::endl;
   return os;
}

#define REFLECT_EVENT(name, ...)                               \
   using json_stream_operator                       = void;    \
   friend bool operator==(const name&, const name&) = default; \
   PSIO_REFLECT(name, __VA_ARGS__)

struct TestEvent
{
   int                       i = 0;
   double                    d = 0;
   std::vector<std::int32_t> v;
   std::string               s;
   REFLECT_EVENT(TestEvent, i, d, v, s)
};

// The rows of queries that select some of the columns of `testevent`: a row
// is read as a record of exactly the selected columns.
struct TestEventNumbers
{
   int    i = 0;
   double d = 0;
   REFLECT_EVENT(TestEventNumbers, i, d)
};

struct TestEventInt
{
   int i = 0;
   REFLECT_EVENT(TestEventInt, i)
};

struct Opt
{
   std::optional<std::int32_t> opt;
   REFLECT_EVENT(Opt, opt)
};

struct Str
{
   std::string s;
   REFLECT_EVENT(Str, s)
};

struct Acct
{
   AccountNumber a;
   REFLECT_EVENT(Acct, a)
};

struct Time
{
   TimePointSec t;
   REFLECT_EVENT(Time, t)
};

TEST_CASE("events")
{
   DefaultTestChain chain;
   auto testService = chain.from(chain.addService<TestService>("Events-TestService.wasm"));
   auto mallory     = chain.from(chain.addAccount("mallory"));

   auto schema = ServiceSchema::make<TestService>();
   std::cout << psio::format_json(psio::to_ijson(schema)) << std::endl;
   expect(testService.to<Packages>().setSchema(schema).trace());
   expect(testService.to<TestService>().send(42, 1.414, std::vector{1}, "a").trace());
   expect(testService.to<TestService>().send(72, 3.14159, std::vector{2}, "b").trace());
   expect(testService.to<Events>()
              .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"testevent"}, 0)
              .trace());
   expect(testService.to<Events>()
              .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"testevent"}, 1)
              .trace());
   expect(testService.to<TestService>().send(42, 2.718, std::vector{3}, "c").trace());
   expect(testService.to<TestService>().send(91, 1.618, std::vector{4}, "d").trace());

   expect(testService.to<Events>()
              .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"opt"}, 0)
              .trace());

   CHECK(mallory.to<Events>()
             .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"opt"}, 0)
             .failed("Wrong sender"));
   CHECK(testService.to<Events>()
             .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"missing"}, 0)
             .failed("Unknown event"));
   CHECK(testService.to<Events>()
             .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"testevent"}, 42)
             .failed("Unknown column"));

   explain(
       chain,
       R"""(SELECT * FROM "history.test-svc.opt" WHERE opt > 10 AND OPT < 100 ORDER BY ROWID)""");

   CHECK(query<TestEvent>(
             chain,
             R"""(SELECT i,d,v,s FROM "history.test-svc.testevent" WHERE d > 2 ORDER BY d)""") ==
         std::vector<TestEvent>{{42, 2.718, {3}, "c"}, {72, 3.14159, {2}, "b"}});

   CHECK(query<TestEventNumbers>(
             chain, R"""(SELECT i,d FROM "history.test-svc.testevent" WHERE d > 2 ORDER BY d)""") ==
         std::vector<TestEventNumbers>{{42, 2.718}, {72, 3.14159}});

   CHECK(query<TestEventInt>(chain,
                             R"""(SELECT i FROM "history.test-svc.testevent" ORDER BY ROWID)""") ==
         std::vector<TestEventInt>{{42}, {72}, {42}, {91}});

   constexpr std::string_view descendingSql =
       R"""(SELECT i FROM "history.test-svc.testevent" ORDER BY ROWID DESC)""";
   CHECK(query<TestEventInt>(chain, descendingSql) ==
         std::vector<TestEventInt>{{91}, {42}, {72}, {42}});

   {
      std::string plan;
      for (const auto& row : query<ExplainQueryPlan>(
               chain, std::string("EXPLAIN QUERY PLAN ") + std::string(descendingSql)))
      {
         if (!plan.empty())
            plan += '\n';
         plan += row.detail;
      }
      INFO(plan);
      CHECK(plan.find("VIRTUAL TABLE INDEX -1:-") != std::string::npos);
      CHECK(plan.find("USE TEMP B-TREE FOR ORDER BY") == std::string::npos);
   }

   CHECK(
       query<TestEventInt>(
           chain,
           R"""(SELECT i FROM "history.test-svc.testevent" WHERE i = '"history.unknown.unknown"')""") ==
       std::vector<TestEventInt>{});

   // optional
   expect(testService.to<TestService>().sendOptional(std::nullopt).trace());
   expect(testService.to<TestService>().sendOptional(42).trace());
   CHECK(query<Opt>(chain, R"""(SELECT * FROM "history.test-svc.opt" ORDER BY ROWID)""") ==
         std::vector<Opt>{{}, {42}});
   CHECK(
       query<Opt>(
           chain,
           R"""(SELECT * FROM "history.test-svc.opt" WHERE opt > 10 AND opt < 100 ORDER BY ROWID)""") ==
       std::vector<Opt>{{42}});

   // optional with 8-bit value
   expect(testService.to<Events>()
              .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"optb"}, 0)
              .trace());
   expect(testService.to<TestService>().sendOptional8(std::nullopt).trace());
   expect(testService.to<TestService>().sendOptional8(42).trace());

   explain(
       chain,
       R"""(SELECT * FROM "history.test-svc.optb" WHERE opt > 10 AND opt < 100 ORDER BY ROWID)""");
   CHECK(query<Opt>(chain, R"""(SELECT * FROM "history.test-svc.optb" ORDER BY ROWID)""") ==
         std::vector<Opt>{{}, {42}});
   CHECK(
       query<Opt>(
           chain,
           R"""(SELECT * FROM "history.test-svc.optb" WHERE opt > 10 AND opt < 100 ORDER BY ROWID)""") ==
       std::vector<Opt>{{42}});

   // string keys
   expect(testService.to<Events>()
              .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"str"}, 0)
              .trace());
   expect(testService.to<TestService>().sendString("").trace());
   expect(testService.to<TestService>().sendString("a").trace());
   expect(testService.to<TestService>().sendString("b").trace());
   CHECK(query<Str>(chain, R"""(SELECT * FROM "history.test-svc.str" ORDER BY ROWID)""") ==
         std::vector<Str>{{""}, {"a"}, {"b"}});
   CHECK(query<Str>(chain,
                    R"""(SELECT * FROM "history.test-svc.str" WHERE s >= 'a' ORDER BY ROWID)""") ==
         std::vector<Str>{{"a"}, {"b"}});

   // account number keys
   expect(testService.to<TestService>().sendAccount(AccountNumber{"tkucanun"}).trace());
   expect(testService.to<TestService>().sendAccount(AccountNumber{"t1201"}).trace());
   expect(testService.to<TestService>().sendAccount(AccountNumber{"s"}).trace());
   CHECK(query<Acct>(chain, R"""(SELECT * FROM "history.test-svc.account" ORDER BY ROWID)""") ==
         std::vector<Acct>{
             {AccountNumber{"tkucanun"}}, {AccountNumber{"t1201"}}, {AccountNumber{"s"}}});
   CHECK(query<Acct>(
             chain,
             R"""(SELECT * FROM "history.test-svc.account" WHERE a >= 't1201' ORDER BY ROWID)""") ==
         std::vector<Acct>{{AccountNumber{"tkucanun"}}, {AccountNumber{"t1201"}}});
   // repeat the query using an index
   expect(testService.to<Events>()
              .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"account"}, 0)
              .trace());
   CHECK(query<Acct>(
             chain,
             R"""(SELECT * FROM "history.test-svc.account" WHERE a >= 't1201' ORDER BY ROWID)""") ==
         std::vector<Acct>{{AccountNumber{"tkucanun"}}, {AccountNumber{"t1201"}}});
   // Verify that an explicit collate on the comparison works
   CHECK(
       query<Acct>(
           chain,
           R"""(SELECT * FROM "history.test-svc.account" WHERE a >= 't1201' COLLATE BINARY ORDER BY ROWID)""") ==
       std::vector<Acct>{{AccountNumber{"tkucanun"}}, {AccountNumber{"t1201"}}});

   // time
   expect(testService.to<TestService>().sendTime(TimePointSec{}).trace());
   CHECK(query<Time>(chain, R"""(SELECT * FROM "history.test-svc.time")""") ==
         std::vector<Time>{{TimePointSec{}}});
}

void clearDb(DbId db)
{
   auto key    = std::vector<char>();
   auto handle = kvOpen(db, key, KvMode::readWrite);
   while (raw::kvGreaterEqual(handle, key.data(), key.size(), 0) != -1)
   {
      key = getKey();
      kvRemoveRaw(handle, key);
   }
   kvClose(handle);
}

TEST_CASE("events snapshot")
{
   DefaultTestChain chain;
   auto testService = chain.from(chain.addService<TestService>("Events-TestService.wasm"));
   auto schema      = ServiceSchema::make<TestService>();
   expect(testService.to<Packages>().setSchema(schema).trace());

   expect(testService.to<TestService>().send(42, 1.414, std::vector{1}, "a").trace());
   expect(testService.to<TestService>().send(72, 3.14159, std::vector{2}, "b").trace());
   expect(testService.to<Events>()
              .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"testevent"}, 0)
              .trace());

   chain.finishBlock();

   // Wipe writeOnly and event databases to simulate the state after loading a snapshot
   clearDb(DbId::writeOnly);
   tester::raw::commitState(chain.nativeHandle());

   chain.startBlock();

   expect(testService.to<TestService>().send(42, 2.718, std::vector{3}, "c").trace());
   expect(testService.to<Events>()
              .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"testevent"}, 1)
              .trace());
   expect(testService.to<TestService>().send(91, 1.618, std::vector{4}, "d").trace());

   CHECK(query<TestEvent>(
             chain,
             R"""(SELECT i,d,v,s FROM "history.test-svc.testevent" WHERE d > 2 ORDER BY d)""") ==
         std::vector<TestEvent>{{42, 2.718, {3}, "c"}});
}

// A history table as a token service's is, of fifty thousand rows, and the
// query a wallet makes of it: the rows that name an account in any of four
// indexed columns, newest first, a page at a time. What such a query costs
// is the rows it comes to (the X-Rows-Visited header of /sql): that must be
// in proportion to what it returns, never to the table.
namespace
{
   struct ActivityOut
   {
      std::uint64_t rowid = 0;
      std::string   memo;
      REFLECT_EVENT(ActivityOut, rowid, memo)
   };

   struct Asked
   {
      std::vector<ActivityOut> rows;
      std::uint64_t            visited = 0;
      HttpStatus               status  = HttpStatus::ok;
      std::string              body;
   };
   Asked ask(TestChain& chain, std::string_view sql)
   {
      // The query, and after it how many rows it came to, as one more row
      auto response = chain.http(makeQuery(
          std::string(sql) + "; SELECT events_rows_visited() AS rowid, 'visited' AS memo"));
      Asked result{.status = response.status,
                   .body   = std::string(response.body.begin(), response.body.end())};
      if (response.status == HttpStatus::ok)
      {
         result.rows = psio::from_ijson<std::vector<ActivityOut>>(response.body);
         REQUIRE(!result.rows.empty());
         REQUIRE(result.rows.back().memo == "visited");
         result.visited = result.rows.back().rowid;
         result.rows.pop_back();
         std::cout << "rows visited " << result.visited << ", returned " << result.rows.size()
                   << ": " << sql << std::endl;
      }
      else
         std::cout << "refused: " << sql << "\n   " << result.body << std::endl;
      return result;
   }
   std::vector<std::string> memos(const Asked& asked)
   {
      std::vector<std::string> result;
      for (const auto& row : asked.rows)
         result.push_back(row.memo);
      return result;
   }
   // The rows of the table that a query is to return, by the table's rule
   template <typename F>
   std::vector<std::string> expected(std::uint32_t n, bool descending, std::size_t limit, F&& keep)
   {
      std::vector<std::string> result;
      for (std::uint32_t k = 0; k < n && result.size() < limit; ++k)
      {
         const auto i   = descending ? n - 1 - k : k;
         const auto row = TestService::activityRow(i);
         if (keep(row))
            result.push_back(row.memo);
      }
      return result;
   }
   bool names(const TestService::ActivityRow& row, std::string_view account)
   {
      const AccountNumber who{account};
      return row.a == who || row.b == who || row.c == who || row.d == who;
   }
}  // namespace

// An integer bound on a real column is compared exactly, as SQLite compares
// them: 2^53 is below 2^53 + 1, though no double is 2^53 + 1. An indexed
// query (d is indexed) answers what the same query answers without the index.
TEST_CASE("events: an integer bound on an indexed real column is exact")
{
   DefaultTestChain chain;
   auto testService = chain.from(chain.addService<TestService>("Events-TestService.wasm"));
   expect(testService.to<Packages>().setSchema(ServiceSchema::make<TestService>()).trace());
   expect(testService.to<Events>()
              .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"testevent"}, 1)
              .trace());
   const double below = 9007199254740992.0;   // 2^53
   const double above = 9007199254740994.0;   // the next double
   const double top   = 9223372036854775808.0;  // 2^63, above every integer
   expect(testService.to<TestService>().send(1, 1.5, std::vector{1}, "a").trace());
   expect(testService.to<TestService>().send(2, below, std::vector{2}, "b").trace());
   expect(testService.to<TestService>().send(3, above, std::vector{3}, "c").trace());
   expect(testService.to<TestService>().send(4, top, std::vector{4}, "d").trace());
   const std::string from = R"""(SELECT i FROM "history.test-svc.testevent" WHERE )""";
   const auto        ints = [&](const std::string& where)
   {
      std::vector<int> out;
      for (const auto& row : query<TestEventInt>(chain, from + where + " ORDER BY d"))
         out.push_back(row.i);
      return out;
   };
   using V = std::vector<int>;
   CHECK(ints("d < 9007199254740993") == V{1, 2});
   CHECK(ints("d <= 9007199254740993") == V{1, 2});
   CHECK(ints("d > 9007199254740993") == V{3, 4});
   CHECK(ints("d >= 9007199254740993") == V{3, 4});
   CHECK(ints("d = 9007199254740993") == V{});
   CHECK(ints("d < 9007199254740992") == V{1});
   CHECK(ints("d <= 9007199254740992") == V{1, 2});
   CHECK(ints("d = 9007199254740992") == V{2});
   // The largest integer is below 2^63
   CHECK(ints("d < 9223372036854775807") == V{1, 2, 3});
   CHECK(ints("d <= 9223372036854775807") == V{1, 2, 3});
   CHECK(ints("d > 9223372036854775807") == V{4});
   CHECK(ints("d >= 9223372036854775807") == V{4});
}

TEST_CASE("events: a wallet's history query comes to the rows it returns, not to the table")
{
   DefaultTestChain chain;
   auto testService = chain.from(chain.addService<TestService>("Events-TestService.wasm"));
   expect(testService.to<Packages>().setSchema(ServiceSchema::make<TestService>()).trace());
   const MethodNumber activity{"activity"};
   // token_id, kind, a, b, c, d: the four account columns are indexed, as
   // tokens indexes them, and the token
   for (std::uint8_t column : {0, 2, 3, 4, 5})
      expect(testService.to<Events>()
                 .addIndex(EventDb::historyEvent, TestService::service, activity, column)
                 .trace());
   const std::uint32_t n = 50000;
   for (std::uint32_t first = 0; first < n; first += 5000)
      expect(testService.to<TestService>().fillActivity(first, 5000).trace());
   chain.finishBlock();

   const std::string table = R"("history.test-svc.activity")";
   const std::string cols  = "SELECT ROWID AS rowid, memo FROM " + table + " WHERE ";
   const std::string page  = " ORDER BY ROWID DESC LIMIT 26";
   // What a wallet leaves out: the account's own fuel use (every other of
   // an ordinary account's rows here)
   const std::string notFuel = " AND NOT (kind = 2)";

   // An account in a handful of rows: all of them, and nothing else read
   {
      auto got = ask(chain, cols + "any_account = 'rare'" + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      const auto want =
          expected(n, true, 26, [](const auto& row) { return names(row, "rare"); });
      REQUIRE(want.size() == 8);
      CHECK(memos(got) == want);
      CHECK(got.visited <= 2 * want.size());
   }
   // The system's account, in two columns of every row: the page, each row
   // once, and the query stops there
   {
      auto got = ask(chain, cols + "any_account = 'vserver'" + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) ==
            expected(n, true, 26, [](const auto& row) { return names(row, "vserver"); }));
      for (std::size_t i = 1; i < got.rows.size(); ++i)
         CHECK(got.rows[i].rowid < got.rows[i - 1].rowid);
      CHECK(got.visited <= 2 * 26);
   }
   // An ordinary account, with the wallet's filter: about every other of
   // its rows is left out after it was read. A constant factor.
   {
      auto got = ask(chain, cols + "any_account = 'alice'" + notFuel + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      const auto want = expected(n, true, 26, [](const auto& row)
                                 { return names(row, "alice") && row.kind != 2; });
      REQUIRE(want.size() == 26);
      CHECK(memos(got) == want);
      CHECK(got.visited <= 4 * 26);
   }
   // One token of an account's rows
   {
      auto got = ask(chain, cols + "any_account = 'alice' AND token_id = 2" + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      const auto want = expected(n, true, 26, [](const auto& row)
                                 { return names(row, "alice") && row.token_id == 2; });
      CHECK(memos(got) == want);
      // Every row of alice's is read until the page is full: hers, not
      // the table's
      CHECK(got.visited <= 100);
   }
   // Oldest first, and the pages that follow one another in each direction
   {
      auto got = ask(chain, cols + "any_account = 'alice' ORDER BY ROWID ASC LIMIT 10");
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      const auto all = expected(n, false, n, [](const auto& row) { return names(row, "alice"); });
      REQUIRE(got.rows.size() == 10);
      CHECK(memos(got) == std::vector<std::string>(all.begin(), all.begin() + 10));
      CHECK(got.visited <= 10);
      // A bound that is no row number: ROWID < 2.5 is ROWID < 3
      {
         const auto third = std::to_string(got.rows[2].rowid);
         const auto upTo  = [&](const std::string& bound)
         {
            auto some = ask(chain, cols + "any_account = 'alice' AND ROWID " + bound +
                                       " ORDER BY ROWID ASC LIMIT 10");
            INFO(some.body);
            REQUIRE(some.status == HttpStatus::ok);
            return memos(some);
         };
         const std::vector<std::string> three(all.begin(), all.begin() + 3);
         const std::vector<std::string> two(all.begin(), all.begin() + 2);
         CHECK(upTo("< " + third + ".5") == three);
         CHECK(upTo("<= " + third + ".5") == three);
         CHECK(upTo("< " + third + ".0") == two);
         CHECK(upTo("<= " + third + ".0") == three);
         CHECK(upTo("< " + third) == two);
         CHECK(upTo("= " + third + ".5").empty());
         CHECK(upTo("= " + third + ".0") == std::vector<std::string>{all[2]});
         CHECK(upTo(">= " + third + ".5") == std::vector<std::string>(all.begin() + 3, all.begin() + 13));
         CHECK(upTo("> " + third + ".5") == std::vector<std::string>(all.begin() + 3, all.begin() + 13));
         CHECK(upTo("< 1e30") == std::vector<std::string>(all.begin(), all.begin() + 10));
         CHECK(upTo("> 1e30").empty());
      }
      auto next = ask(chain, cols + "any_account = 'alice' AND ROWID > " +
                                 std::to_string(got.rows.back().rowid) + " ORDER BY ROWID ASC LIMIT 10");
      INFO(next.body);
      REQUIRE(next.status == HttpStatus::ok);
      CHECK(memos(next) == std::vector<std::string>(all.begin() + 10, all.begin() + 20));
      CHECK(next.visited <= 10);
      auto newest = ask(chain, cols + "any_account = 'alice'" + page);
      REQUIRE(newest.rows.size() == 26);
      auto older = ask(chain, cols + "any_account = 'alice' AND ROWID < " +
                                  std::to_string(newest.rows.back().rowid) + page);
      INFO(older.body);
      REQUIRE(older.status == HttpStatus::ok);
      CHECK(memos(older) == std::vector<std::string>(all.rbegin() + 26, all.rbegin() + 52));
      CHECK(older.visited <= 26);
   }
   // An account that is in no row, and a text that is no account
   {
      auto got = ask(chain, cols + "any_account = 'nobody'" + page);
      CHECK(got.status == HttpStatus::ok);
      CHECK(got.rows.empty());
      CHECK(got.visited == 0);
   }
   // One indexed column, by equality, with a limit: its index, not a walk
   // of the table credited with the limit
   {
      auto got = ask(chain, cols + "b = 'rare'" + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(got.rows.size() == 8);
      CHECK(got.visited <= 8);
   }
   // A query may come to a few thousand rows (a page and what its filters
   // leave out, generously), and that costs no more memory than a few
   // (the reader frees what a row took). One that comes to more is
   // stopped, and told why, long before the service's memory is gone.
   for (std::uint32_t k : {250, 1000, 4000, 8000, 16000, 50000})
   {
      auto got = ask(chain, "SELECT count(*) AS rowid, 'n' AS memo FROM (SELECT kind, memo FROM " +
                                table + " WHERE kind < 100 AND memo <> 'x' ORDER BY ROWID LIMIT " +
                                std::to_string(k) + ")");
      INFO("rows asked for: " << k << "; " << got.body);
      if (k <= 4000)
      {
         CHECK(got.status == HttpStatus::ok);
         CHECK(got.visited == k);
      }
      else
      {
         CHECK(got.status != HttpStatus::ok);
         CHECK(got.body.find("would read the whole table") != std::string::npos);
      }
   }
   // What a row took is given back: one call that comes to 24000 rows in
   // six statements, each within its bound, ends. (With an allocator that
   // never frees, the service's memory was gone before 16000.)
   {
      std::string six;
      for (int i = 0; i < 6; ++i)
         six += "SELECT count(*) AS rowid, 'n' AS memo FROM (SELECT kind, memo FROM " + table +
                " WHERE kind < 100 AND memo <> 'x' AND ROWID > " + std::to_string(i) +
                " ORDER BY ROWID LIMIT 4000); ";
      six.resize(six.size() - 2);
      auto got = ask(chain, six);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(got.rows.size() == 6);
      CHECK(got.visited == 24000);
   }
   // The same asked as an OR of the four columns, which is how it was
   // asked before: whatever plan SQLite makes of it, it does not read the
   // table to its end. Either it is answered from the indexes, or it is
   // stopped with a message that says what to ask instead.
   {
      explain(chain, cols + "(a = 'rare' OR b = 'rare' OR c = 'rare' OR d = 'rare')" + page);
      auto got =
          ask(chain, cols + "(a = 'rare' OR b = 'rare' OR c = 'rare' OR d = 'rare')" + page);
      INFO(got.body);
      if (got.status == HttpStatus::ok)
      {
         CHECK(got.rows.size() == 8);
         CHECK(got.visited <= 100);
      }
      else
         CHECK(got.body.find("would read the whole table") != std::string::npos);
   }
   // And a query with nothing to go by is stopped, not left to run until
   // the service's memory is gone
   {
      auto got = ask(chain, cols + "memo = 'not there'" + page);
      INFO(got.body);
      CHECK(got.status != HttpStatus::ok);
      CHECK(got.body.find("would read the whole table") != std::string::npos);
      CHECK(got.body.find("any_account") != std::string::npos);
   }
}

// What a query asks is what it is answered, whatever values it asks with
// (gofractally/psibase#2342): a bound on the row number that is not a whole
// number, or not a number, admits the rows SQL says it admits; and an
// account is asked for by its name, so that NULL, a number, the empty text
// and a text that is no name are in no row, though rows there are that
// name nobody in a column (account zero: what is minted comes from nowhere).
namespace
{
   struct Bound
   {
      std::string                        sql;   // what follows "ROWID "
      std::function<bool(std::uint64_t)> keep;  // of a row's number
   };
   // The bounds around the row `at`, and the ones that are no number
   std::vector<Bound> bounds(std::uint64_t at)
   {
      const auto whole = std::to_string(at);
      const auto above = whole + ".5";
      const auto below = std::to_string(at - 1) + ".5";
      const auto all   = [](std::uint64_t) { return true; };
      const auto none  = [](std::uint64_t) { return false; };
      return {
          {"< " + whole, [=](auto id) { return id < at; }},
          {"<= " + whole, [=](auto id) { return id <= at; }},
          {"> " + whole, [=](auto id) { return id > at; }},
          {">= " + whole, [=](auto id) { return id >= at; }},
          {"= " + whole, [=](auto id) { return id == at; }},
          // not a whole number
          {"< " + above, [=](auto id) { return id <= at; }},
          {"<= " + above, [=](auto id) { return id <= at; }},
          {"> " + above, [=](auto id) { return id > at; }},
          {">= " + above, [=](auto id) { return id > at; }},
          {"= " + above, none},
          {"< " + below, [=](auto id) { return id < at; }},
          {"<= " + below, [=](auto id) { return id < at; }},
          {"> " + below, [=](auto id) { return id >= at; }},
          {">= " + below, [=](auto id) { return id >= at; }},
          // a whole number written as a real, and as text
          {"< " + whole + ".0", [=](auto id) { return id < at; }},
          {">= " + whole + ".0", [=](auto id) { return id >= at; }},
          {"= " + whole + ".0", [=](auto id) { return id == at; }},
          {"<= '" + whole + "'", [=](auto id) { return id <= at; }},
          {"> '" + above + "'", [=](auto id) { return id > at; }},
          // beyond every row number
          {"< 1e30", all},
          {"<= 1e30", all},
          {"> 1e30", none},
          {">= 1e30", none},
          {"= 1e30", none},
          {"< -1e30", none},
          {"> -1e30", all},
          {"< 9223372036854775807", all},
          {"> 9223372036854775807", none},
          {"< -1", none},
          {"> -1", all},
          {">= -0.5", all},
          {"< 0.5", none},
          {"< 0", none},
          // NULL: no comparison with it holds
          {"< NULL", none},
          {"<= NULL", none},
          {"> NULL", none},
          {">= NULL", none},
          {"= NULL", none},
          // a text that is no number, and a blob, come after every number
          {"< 'abc'", all},
          {"<= 'abc'", all},
          {"> 'abc'", none},
          {">= 'abc'", none},
          {"= 'abc'", none},
          {"< x'00'", all},
          {"> x'00'", none},
      };
   }
   // `where` asked with every bound, both orders: the rows of `rows` (in
   // row order) that the bound admits
   void checkBounds(TestChain&                      chain,
                    const std::string&              where,
                    const std::vector<ActivityOut>& rows,
                    std::uint64_t                   at)
   {
      for (const auto& bound : bounds(at))
         for (bool descending : {false, true})
         {
            std::vector<std::uint64_t> want;
            for (const auto& row : rows)
               if (bound.keep(row.rowid))
                  want.push_back(row.rowid);
            if (descending)
               std::ranges::reverse(want);
            auto got = ask(chain, where + " AND ROWID " + bound.sql + " ORDER BY ROWID " +
                                      (descending ? "DESC" : "ASC"));
            INFO(where << " AND ROWID " << bound.sql << (descending ? " DESC" : " ASC") << ": "
                       << got.body);
            REQUIRE(got.status == HttpStatus::ok);
            std::vector<std::uint64_t> ids;
            for (const auto& row : got.rows)
               ids.push_back(row.rowid);
            CHECK(ids == want);
            // sought, not filtered: the rows it returns are the rows read
            CHECK(got.visited == want.size());
         }
   }
}  // namespace

TEST_CASE("events: a query is answered as SQL says, whatever its values are")
{
   DefaultTestChain chain;
   auto testService = chain.from(chain.addService<TestService>("Events-TestService.wasm"));
   expect(testService.to<Packages>().setSchema(ServiceSchema::make<TestService>()).trace());
   expect(testService.to<Events>()
              .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"account"}, 0)
              .trace());
   // Rows that name alice, bob, and nobody (account zero)
   const AccountNumber nobody{};
   const AccountNumber alice{"alice"};
   const AccountNumber bob{"bob"};
   for (auto who : {alice, nobody, alice, bob, alice, nobody, alice, alice, bob, nobody, alice})
      expect(testService.to<TestService>().sendAccount(who).trace());
   chain.finishBlock();

   const std::string cols = R"(SELECT ROWID AS rowid, a AS memo FROM "history.test-svc.account" WHERE )";
   const std::string order = " ORDER BY ROWID";
   auto              all   = ask(chain, cols + "ROWID >= 0" + order);
   REQUIRE(all.status == HttpStatus::ok);
   REQUIRE(all.rows.size() == 11);
   std::vector<ActivityOut> ofAlice, ofNobody;
   for (const auto& row : all.rows)
   {
      if (row.memo == "alice")
         ofAlice.push_back(row);
      if (row.memo == "")
         ofNobody.push_back(row);
   }
   REQUIRE(ofAlice.size() == 6);
   REQUIRE(ofNobody.size() == 3);

   // ---- an account is asked for by its name ----
   {
      auto got = ask(chain, cols + "any_account = 'alice'" + order);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(got.rows == ofAlice);
      CHECK(got.visited == 6);
   }
   // NULL equals nothing; a number is no name; nor is the empty text, nor
   // a text that is not a name: no row, and none read
   for (const char* value :
        {"NULL", "0", "0.0", "''", "'Not A Name'", "'ALICE'", "x'00'", "x''", "5", "-1"})
   {
      auto got = ask(chain, cols + "any_account = " + value + order);
      INFO("any_account = " << value << ": " << got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(got.rows.empty());
      CHECK(got.visited == 0);
   }
   // One column by equality. NULL equals nothing, and a text that is no
   // name is no account's: none, and none read.
   for (const char* value : {"NULL", "'Not A Name'", "'ALICE'", "0", "0.0", "-1"})
   {
      auto got = ask(chain, cols + "a = " + value + order);
      INFO("a = " << value << ": " << got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(got.rows.empty());
      CHECK(got.visited == 0);
   }
   {
      auto got = ask(chain, cols + "a = 'alice'" + order);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(got.rows == ofAlice);
      CHECK(got.visited == 6);
      // The column's text in a row that names nobody is the empty text,
      // and that is what the empty text equals: a column's own value
      auto empty = ask(chain, cols + "a = ''" + order);
      REQUIRE(empty.status == HttpStatus::ok);
      CHECK(empty.rows == ofNobody);
      CHECK(empty.visited == 3);
   }

   // ---- bounds on the row number ----
   // the rows that name an account (the indexes, merged)
   checkBounds(chain, cols + "any_account = 'alice'", ofAlice, ofAlice[2].rowid);
   checkBounds(chain, cols + "any_account = 'alice'", ofAlice, ofAlice[2].rowid + 1);
   // the rows themselves
   checkBounds(chain, cols + "a IS NOT NULL", all.rows, all.rows[4].rowid);
   // Two bounds, neither a whole number
   {
      auto got = ask(chain, cols + "any_account = 'alice' AND ROWID > " +
                                std::to_string(ofAlice[0].rowid) + ".5 AND ROWID < " +
                                std::to_string(ofAlice[4].rowid) + ".5 ORDER BY ROWID DESC");
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(got.rows == std::vector<ActivityOut>{ofAlice[4], ofAlice[3], ofAlice[2], ofAlice[1]});
      CHECK(got.visited == 4);
   }
}

// One token of an account's history. An account that is paid a fee by every
// billed transaction is in fifty thousand rows of the token fees are paid
// in and in a handful of another: with the indexes over one column, the
// handful is found by reading the fifty thousand. An index over (account
// column, token) for each account column makes it a read of the handful.
namespace
{
   using LedgerRow = TestService::LedgerRow;
   template <typename F>
   std::vector<std::string> expectedLedger(bool descending, std::size_t limit, F&& keep)
   {
      const auto               n = TestService::ledgerRows;
      std::vector<std::string> result;
      for (std::uint32_t k = 0; k < n && result.size() < limit; ++k)
      {
         const auto row = TestService::ledgerRow(descending ? n - 1 - k : k);
         if (keep(row))
            result.push_back(row.memo);
      }
      return result;
   }
   bool names(const LedgerRow& row, std::string_view account)
   {
      const AccountNumber who{account};
      return row.a == who || row.b == who || row.c == who || row.d == who;
   }
   // tokens's NOT_OWN_FUEL_USE (packages/user/Tokens/query-service), with
   // the account written out
   std::string notOwnFuelUse(const std::string& who)
   {
      return " AND NOT (from_kind = 2 AND b = '" + who + "' AND NOT (c = '" + who + "' AND d = '" +
             who + "' AND to_kind = 0))" + " AND NOT (to_kind = 2 AND d = '" + who +
             "' AND from_kind = 0 AND a = c AND b = c)";
   }
   bool ownFuelUse(const LedgerRow& row, std::string_view account)
   {
      const AccountNumber who{account};
      return (row.from_kind == 2 && row.b == who &&
              !(row.c == who && row.d == who && row.to_kind == 0)) ||
             (row.to_kind == 2 && row.d == who && row.from_kind == 0 && row.a == row.c &&
              row.b == row.c);
   }
   bool stopped(const Asked& asked)
   {
      return asked.status != HttpStatus::ok &&
             asked.body.find("would read the whole table") != std::string::npos;
   }
}  // namespace

TEST_CASE("events: one token of an account's history is read from an index over the two")
{
   DefaultTestChain chain;
   auto testService = chain.from(chain.addService<TestService>("Events-TestService.wasm"));
   expect(testService.to<Packages>().setSchema(ServiceSchema::make<TestService>()).trace());
   const MethodNumber ledger{"ledger"};
   // token_id, kind, a, b, c, d, ...: as tokens's activity. The four
   // account columns are indexed, and three of them with the token as
   // well: d, the column the fee receiver is in, is left for later.
   for (std::uint8_t column : {2, 3, 4, 5})
      expect(testService.to<Events>()
                 .addIndex(EventDb::historyEvent, TestService::service, ledger, column)
                 .trace());
   for (std::uint8_t column : {2, 3, 4})
      expect(testService.to<Events>()
                 .addCompositeIndex(EventDb::historyEvent, TestService::service, ledger, column, 0)
                 .trace());
   // What cannot be an index over two columns
   CHECK(testService.to<Events>()
             .addCompositeIndex(EventDb::historyEvent, TestService::service, ledger, 2, 2)
             .failed("An index over a column twice"));
   CHECK(testService.to<Events>()
             .addCompositeIndex(EventDb::historyEvent, TestService::service, ledger, 7, 0)
             .failed("first 7 columns"));
   CHECK(testService.to<Events>()
             .addCompositeIndex(EventDb::historyEvent, TestService::service, ledger, 2, 11)
             .failed("Unknown column"));
   chain.finishBlock();

   const std::uint32_t n = TestService::ledgerRows;
   for (std::uint32_t first = 0; first < n; first += 5000)
      expect(
          testService.to<TestService>().fillLedger(first, std::min<std::uint32_t>(5000, n - first)).trace());
   chain.finishBlock();

   const std::string table = R"("history.test-svc.ledger")";
   const std::string cols  = "SELECT ROWID AS rowid, memo FROM " + table + " WHERE ";
   const std::string desc  = " ORDER BY ROWID DESC LIMIT ";
   const std::string asc   = " ORDER BY ROWID ASC LIMIT ";
   const std::string page  = desc + "26";

   const auto feesToken1 = [](const LedgerRow& row) { return names(row, "fees") && row.token_id == 1; };
   const auto feesToken2 = [](const LedgerRow& row) { return names(row, "fees") && row.token_id == 2; };
   const auto aliceToken3 = [](const LedgerRow& row)
   { return names(row, "alice") && row.token_id == 3; };
   // The shape: very many rows of one token, five of the other
   REQUIRE(expectedLedger(true, n, feesToken1).size() > 49000);
   REQUIRE(expectedLedger(true, n, feesToken2).size() == 5);

   // ---- d has no index over (d, token): answered as without any ----
   // The fee receiver's rows of token 2, newest first: the newest is ten
   // thousand rows down its history. The right rows cannot be had within
   // the bound, and the query is stopped and says so.
   {
      auto got = ask(chain, cols + "any_account = 'fees' AND token_id = 2" + page);
      INFO(got.body);
      CHECK(stopped(got));
   }
   // Oldest first, the first of them is its 78th row: read, and right
   {
      auto got = ask(chain, cols + "any_account = 'fees' AND token_id = 2" + asc + "1");
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) == expectedLedger(false, 1, feesToken2));
      CHECK(got.visited == 78);
   }
   // An account in a few hundred rows: the right rows, by reading hers of
   // every token
   {
      auto got = ask(chain, cols + "any_account = 'alice' AND token_id = 3" + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) == expectedLedger(true, 26, aliceToken3));
      CHECK(got.visited > 2 * 26);
      CHECK(got.visited < 200);
   }

   // ---- the index over (d, token) is asked for: the table has its rows ----
   expect(testService.to<Events>()
              .addCompositeIndex(EventDb::historyEvent, TestService::service, ledger, 5, 0)
              .trace());
   // asked for twice: once
   expect(testService.to<Events>()
              .addCompositeIndex(EventDb::historyEvent, TestService::service, ledger, 5, 0)
              .trace());
   chain.finishBlock();
   // It is built from the rows there are, a bounded number of them in each
   // block that has history events (EventIndex: 1000), and until it is
   // built queries are answered as before. No block does the whole of it.
   int blocks = 0;
   for (;; ++blocks)
   {
      auto got = ask(chain, cols + "any_account = 'fees' AND token_id = 2" + page);
      if (got.status == HttpStatus::ok)
      {
         CHECK(memos(got) == expectedLedger(true, 26, feesToken2));
         CHECK(got.visited == 5);
         break;
      }
      INFO("after " << blocks << " blocks: " << got.body);
      REQUIRE(stopped(got));
      REQUIRE(blocks < 200);
      expect(testService.to<TestService>().sendString("block " + std::to_string(blocks)).trace());
      chain.finishBlock();
   }
   std::cout << "the index over (d, token_id) of " << n << " rows was built in " << blocks
             << " blocks" << std::endl;
   CHECK(blocks >= n / 1000);
   CHECK(blocks <= n / 1000 + 5);

   // ---- every account column has its index with the token ----
   explain(chain, cols + "any_account = 'fees' AND token_id = 2" + page);
   // (a) the fee receiver's five rows of token 2: five rows read
   {
      auto got = ask(chain, cols + "any_account = 'fees' AND token_id = 2" + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      const auto want = expectedLedger(true, 26, feesToken2);
      REQUIRE(want.size() == 5);
      CHECK(memos(got) == want);
      CHECK(got.visited == 5);
      auto oldest = ask(chain, cols + "any_account = 'fees' AND token_id = 2" + asc + "26");
      REQUIRE(oldest.status == HttpStatus::ok);
      CHECK(memos(oldest) == expectedLedger(false, 26, feesToken2));
      CHECK(oldest.visited == 5);
   }
   // A token it has no row of, and a value no token has
   for (const char* token : {"4", "-1", "2.5", "4294967296", "'x'", "NULL"})
   {
      auto got = ask(chain, cols + "any_account = 'fees' AND token_id = " + token + page);
      INFO(token << ": " << got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(got.rows.empty());
      CHECK(got.visited == 0);
   }
   // (b) its rows of token 1, of which there are fifty thousand: a page
   {
      auto got = ask(chain, cols + "any_account = 'fees' AND token_id = 1" + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) == expectedLedger(true, 26, feesToken1));
      CHECK(got.visited == 26);
   }
   // (c) the pages that follow one another, either way, by the cursors of
   // first/after and last/before: contiguous, no row twice (fees is in c
   // and d of every other row), each page its own rows read
   {
      const std::string        where = cols + "any_account = 'fees' AND token_id = 1";
      const auto               all   = expectedLedger(true, n, feesToken1);
      std::vector<std::string> newestFirst;
      std::vector<std::uint64_t> ids;
      std::string              before;
      for (int p = 0; p < 4; ++p)
      {
         auto got = ask(chain, where + before + page);
         INFO(got.body);
         REQUIRE(got.status == HttpStatus::ok);
         REQUIRE(got.rows.size() == 26);
         CHECK(got.visited == 26);
         for (const auto& row : got.rows)
         {
            newestFirst.push_back(row.memo);
            ids.push_back(row.rowid);
         }
         before = " AND ROWID < " + std::to_string(got.rows.back().rowid);
      }
      CHECK(newestFirst == std::vector<std::string>(all.begin(), all.begin() + 4 * 26));
      for (std::size_t i = 1; i < ids.size(); ++i)
         CHECK(ids[i] < ids[i - 1]);
      // back up from the last row of those, oldest first: the same rows
      std::vector<std::string> oldestFirst;
      std::string              after = " AND ROWID >= " + std::to_string(ids.back());
      for (int p = 0; p < 4; ++p)
      {
         auto got = ask(chain, where + after + asc + "26");
         INFO(got.body);
         REQUIRE(got.status == HttpStatus::ok);
         REQUIRE(got.rows.size() == 26);
         CHECK(got.visited == 26);
         for (const auto& row : got.rows)
            oldestFirst.push_back(row.memo);
         after = " AND ROWID > " + std::to_string(got.rows.back().rowid);
      }
      CHECK(oldestFirst == std::vector<std::string>(newestFirst.rbegin(), newestFirst.rend()));
      // between two cursors
      {
         auto got = ask(chain, where + " AND ROWID < " + std::to_string(ids[10]) +
                                   " AND ROWID > " + std::to_string(ids[20]) + page);
         INFO(got.body);
         REQUIRE(got.status == HttpStatus::ok);
         CHECK(memos(got) ==
               std::vector<std::string>(newestFirst.begin() + 11, newestFirst.begin() + 20));
         CHECK(got.visited == 9);
      }
      // An account that is in three columns of some of its rows, all its
      // rows of one token, ten at a time to the end, either way
      for (bool descending : {true, false})
      {
         const auto               want = expectedLedger(descending, n, aliceToken3);
         std::vector<std::string> pages;
         std::uint64_t            visited = 0;
         std::string              cursor;
         for (;;)
         {
            auto got = ask(chain, cols + "any_account = 'alice' AND token_id = 3" + cursor +
                                      (descending ? desc : asc) + "10");
            INFO(got.body);
            REQUIRE(got.status == HttpStatus::ok);
            visited += got.visited;
            for (const auto& row : got.rows)
               pages.push_back(row.memo);
            if (got.rows.size() < 10)
               break;
            cursor = std::string(" AND ROWID ") + (descending ? "< " : "> ") +
                     std::to_string(got.rows.back().rowid);
         }
         REQUIRE(want.size() > 100);
         CHECK(pages == want);
         CHECK(visited == want.size());
      }
   }
   // Bounds on the row number that are not whole numbers, or no numbers
   // (gofractally/psibase#2342), with the indexes over two columns: the
   // rows SQL admits, sought and not filtered
   {
      const std::string where = cols + "any_account = 'alice' AND token_id = 3";
      auto              hers  = ask(chain, where + " ORDER BY ROWID");
      REQUIRE(hers.status == HttpStatus::ok);
      REQUIRE(hers.rows.size() == expectedLedger(false, n, aliceToken3).size());
      checkBounds(chain, where, hers.rows, hers.rows[hers.rows.size() / 2].rowid);
      checkBounds(chain, where, hers.rows, hers.rows[3].rowid + 1);
      // and who is asked for is an account, by its name
      for (const char* who : {"NULL", "0", "''", "'Not A Name'"})
      {
         auto got = ask(chain, cols + "any_account = " + who + " AND token_id = 3" + page);
         INFO(who << ": " << got.body);
         REQUIRE(got.status == HttpStatus::ok);
         CHECK(got.rows.empty());
         CHECK(got.visited == 0);
      }
   }
   // (e) the account alone, of any token: the indexes over one column, as
   // before. Each row once, and the page is what is read.
   {
      auto got = ask(chain, cols + "any_account = 'fees'" + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) ==
            expectedLedger(true, 26, [](const auto& row) { return names(row, "fees"); }));
      for (std::size_t i = 1; i < got.rows.size(); ++i)
         CHECK(got.rows[i].rowid < got.rows[i - 1].rowid);
      CHECK(got.visited == 26);
      auto few = ask(chain, cols + "any_account = 'alice'" + asc + "500");
      REQUIRE(few.status == HttpStatus::ok);
      const auto want =
          expectedLedger(false, 500, [](const auto& row) { return names(row, "alice"); });
      CHECK(memos(few) == want);
      CHECK(few.visited == want.size());
      // and one column by equality: its own index
      auto one = ask(chain, cols + "d = 'alice'" + asc + "500");
      REQUIRE(one.status == HttpStatus::ok);
      const auto inD = expectedLedger(false, 500, [](const auto& row)
                                      { return row.d == AccountNumber{"alice"}; });
      CHECK(memos(one) == inD);
      CHECK(one.visited == inD.size());
   }
   // (f) a wallet's query: the account, the token, and not the use of the
   // account's own fuel. What the filter leaves out was read: here every
   // other row of hers, a constant factor, and no row of another token.
   {
      const auto wallet = [](const LedgerRow& row)
      { return names(row, "alice") && row.token_id == 3 && !ownFuelUse(row, "alice"); };
      auto got = ask(chain, cols + "any_account = 'alice' AND token_id = 3" +
                                notOwnFuelUse("alice") + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      const auto want = expectedLedger(true, 26, wallet);
      REQUIRE(want.size() == 26);
      CHECK(memos(got) == want);
      CHECK(got.visited <= 2 * 26 + 2);
      // the page after it
      auto next = ask(chain, cols + "any_account = 'alice' AND token_id = 3" +
                                 notOwnFuelUse("alice") + " AND ROWID < " +
                                 std::to_string(got.rows.back().rowid) + page);
      INFO(next.body);
      REQUIRE(next.status == HttpStatus::ok);
      const auto both = expectedLedger(true, 52, wallet);
      CHECK(memos(next) == std::vector<std::string>(both.begin() + 26, both.end()));
      CHECK(next.visited <= 2 * 26 + 2);
      // The fee receiver's own wallet, token 2: its five rows, none left out
      auto fees = ask(chain, cols + "any_account = 'fees' AND token_id = 2" +
                                 notOwnFuelUse("fees") + page);
      INFO(fees.body);
      REQUIRE(fees.status == HttpStatus::ok);
      CHECK(memos(fees) == expectedLedger(true, 26, [&](const auto& row)
                                          { return feesToken2(row) && !ownFuelUse(row, "fees"); }));
      CHECK(fees.rows.size() == 5);
      CHECK(fees.visited == 5);
   }
   // Rows that arrive once the indexes are there are in them
   {
      expect(testService.to<TestService>().fillLedger(77, 1).trace());
      chain.finishBlock();
      auto got = ask(chain, cols + "any_account = 'fees' AND token_id = 2" + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      REQUIRE(got.rows.size() == 6);
      CHECK(got.rows[0].memo == "77");
      CHECK(got.visited == 6);
   }
}

// What a block's history costs the indexer in memory is not what the block
// has of it: a block of twenty thousand events of eleven columns, each in
// nine indexes, is stored and indexed. (The indexer was built with the
// allocator that never frees: between 5000 and 8000 such events in a block
// with the four indexes over one column, and between 4000 and 4500 with
// four more over two, its memory was gone, and the block's history with it.)
TEST_CASE("events: a block with very many history events is indexed")
{
   DefaultTestChain chain;
   auto testService = chain.from(chain.addService<TestService>("Events-TestService.wasm"));
   expect(testService.to<Packages>().setSchema(ServiceSchema::make<TestService>()).trace());
   const MethodNumber ledger{"ledger"};
   for (std::uint8_t column : {2, 3, 4, 5})
   {
      expect(testService.to<Events>()
                 .addIndex(EventDb::historyEvent, TestService::service, ledger, column)
                 .trace());
      expect(testService.to<Events>()
                 .addCompositeIndex(EventDb::historyEvent, TestService::service, ledger, column, 0)
                 .trace());
   }
   chain.finishBlock();
   const std::uint32_t n = 20000;
   expect(testService.to<TestService>().fillLedger(0, n).trace());
   chain.finishBlock();
   const std::string cols = R"(SELECT ROWID AS rowid, memo FROM "history.test-svc.ledger" WHERE )";
   auto newest = ask(chain, cols + "any_account = 'fees' ORDER BY ROWID DESC LIMIT 1");
   INFO(newest.body);
   REQUIRE(newest.status == HttpStatus::ok);
   REQUIRE(newest.rows.size() == 1);
   CHECK(newest.rows[0].memo == std::to_string(n - 1));
   // all of one block: the block's number is the upper half of a row's
   auto oldest = ask(chain, cols + "any_account = 'fees' ORDER BY ROWID ASC LIMIT 1");
   REQUIRE(oldest.rows.size() == 1);
   CHECK(oldest.rows[0].memo == "0");
   CHECK((oldest.rows[0].rowid >> 32) == (newest.rows[0].rowid >> 32));
   CHECK(newest.rows[0].rowid - oldest.rows[0].rowid == n - 1);
   auto two = ask(chain, cols + "any_account = 'fees' AND token_id = 2 ORDER BY ROWID DESC LIMIT 26");
   INFO(two.body);
   REQUIRE(two.status == HttpStatus::ok);
   CHECK(memos(two) == std::vector<std::string>{"10078", "77"});
   CHECK(two.visited == 2);
}

// ---- a column group: any of several tuples of columns ----
//
// tokens's activity has the address funds left in four columns and the
// address they are at now in four others. The history of ONE address in one
// token is a group of the two tuples with the token as its second column
// (Events::addGroupIndex): read from the two members' indexes, merged.
namespace
{
   using EscrowRow = TestService::EscrowRow;
   using Address   = TestService::Address;
   Address fromOf(const EscrowRow& row) { return {row.a, row.b, row.from_kind, row.from_tag}; }
   Address toOf(const EscrowRow& row) { return {row.c, row.d, row.to_kind, row.to_tag}; }
   template <typename F>
   std::vector<std::string> expectedEscrow(bool descending, std::size_t limit, F&& keep)
   {
      const auto               n = TestService::escrowRows;
      std::vector<std::string> result;
      for (std::uint32_t k = 0; k < n && result.size() < limit; ++k)
      {
         const auto row = TestService::escrowRow(descending ? n - 1 - k : k);
         if (keep(row))
            result.push_back(row.memo);
      }
      return result;
   }
   auto at(const Address& address, std::uint32_t token)
   {
      return [=](const EscrowRow& row)
      { return row.token_id == token && (fromOf(row) == address || toOf(row) == address); };
   }
   // The condition, with the values written out
   std::string whereAddress(const Address& address, const std::string& token)
   {
      return "any_address_0 = '" + address.trustee.str() + "' AND any_address_1 = '" +
             address.beneficiary.str() + "' AND any_address_2 = " + std::to_string(address.kind) +
             " AND any_address_3 = '" + address.tag + "' AND token_id = " + token;
   }
   bool refused(const Asked& asked, std::string_view words)
   {
      return asked.status != HttpStatus::ok && asked.body.find(words) != std::string::npos;
   }
   using Members = std::vector<std::vector<std::uint16_t>>;
   const Members addressMembers{{2, 3, 6, 8}, {4, 5, 7, 9}};
   void fillEscrow(DefaultTestChain& chain, auto& testService)
   {
      const std::uint32_t n = TestService::escrowRows;
      for (std::uint32_t first = 0; first < n; first += 4000)
      {
         expect(testService.template to<TestService>()
                    .fillEscrow(first, std::min<std::uint32_t>(4000, n - first))
                    .trace());
         chain.finishBlock();
      }
   }
}  // namespace

TEST_CASE("events: one address of a table with two is read from a group's indexes")
{
   DefaultTestChain chain;
   auto testService = chain.from(chain.addService<TestService>("Events-TestService.wasm"));
   expect(testService.to<Packages>().setSchema(ServiceSchema::make<TestService>()).trace());
   const MethodNumber escrow{"escrow"};
   auto declare = [&](std::string name, Members members,
                      std::uint8_t second)
   {
      return testService.to<Events>().addGroupIndex(EventDb::historyEvent, TestService::service,
                                                    escrow, std::move(name), std::move(members),
                                                    second);
   };
   // What is no group
   CHECK(declare("Any", addressMembers, 0).failed("A group's name"));
   CHECK(declare("any_account", addressMembers, 0).failed("any_account is not a group's name"));
   CHECK(declare("from", addressMembers, 0).failed("The event has a column named"));
   CHECK(declare("g", {}, 0).failed("from 1 to 4 members"));
   CHECK(declare("g", {{2}, {3}, {4}, {5}, {6}}, 0).failed("from 1 to 4 members"));
   CHECK(declare("g", {{}}, 0).failed("from 1 to 6 columns"));
   CHECK(declare("g", {{2, 3, 4, 5, 6, 7, 8}}, 0).failed("from 1 to 6 columns"));
   CHECK(declare("g", {{2, 3}, {4}}, 0).failed("of one length"));
   CHECK(declare("g", {{2, 12}}, 0).failed("Unknown column 12: the event has 12"));
   CHECK(declare("g", {{2, 300}}, 0).failed("Unknown column 300"));
   CHECK(declare("g", {{2, 3}}, 12).failed("Unknown column"));
   CHECK(declare("g", {{2, 0}}, 0).failed("in none of its members"));
   CHECK(declare("g", {{2, 2}}, 0).failed("a column twice"));
   CHECK(declare("g", {{2, 3}, {2, 3}}, 0).failed("a member twice"));
   CHECK(declare("g", {{2, 6}, {6, 2}}, 0).failed("alike in type"));
   CHECK(declare("g", {{2, 0}, {3, 10}}, 1).failed("alike in type"));
   CHECK(testService.to<Events>()
             .addGroupIndex(EventDb::historyEvent, TestService::service, MethodNumber{"testevent"},
                            "g", Members{{0}}, 1)
             .failed("an integer, an account, a string or bytes"));
   CHECK(testService.to<Events>()
             .addGroupIndex(EventDb::historyEvent, TestService::service, MethodNumber{"opt"}, "g",
                            Members{{0}}, 0)
             .failed("is not optional"));
   CHECK(chain.from(chain.addAccount("mallory"))
             .to<Events>()
             .addGroupIndex(EventDb::historyEvent, TestService::service, escrow, "g",
                            addressMembers, 0)
             .failed("Wrong sender"));
   chain.finishBlock();

   const std::string table = R"("history.test-svc.escrow")";
   const std::string cols  = "SELECT ROWID AS rowid, memo FROM " + table + " WHERE ";
   const std::string desc  = " ORDER BY ROWID DESC LIMIT ";
   const std::string asc   = " ORDER BY ROWID ASC LIMIT ";
   const std::string page  = desc + "26";
   const auto        addr  = TestService::escrowAddress();
   const std::uint32_t n   = TestService::escrowRows;

   // No group yet: the columns are not there
   {
      auto got = ask(chain, cols + whereAddress(addr, "1") + page);
      CHECK(got.status != HttpStatus::ok);
   }

   // ---- half the rows, then the group is declared: built from them ----
   for (std::uint32_t first = 0; first < 8000; first += 4000)
   {
      expect(testService.to<TestService>().fillEscrow(first, 4000).trace());
      chain.finishBlock();
   }
   expect(declare("any_address", addressMembers, 0).trace());
   chain.finishBlock();
   // Until both members' indexes are built the query is refused, in
   // words, and nothing is read: 1000 rows of an index in each block that
   // has history events, the two one after the other. (Every transaction
   // of this test is a block of its own, and every block here has
   // history events.)
   int blocks = 0;
   for (;; ++blocks)
   {
      auto got = ask(chain, cols + whereAddress(addr, "1") + page);
      if (got.status == HttpStatus::ok)
         break;
      INFO("after " << blocks << " blocks: " << got.body);
      REQUIRE(refused(got, "The index any_address of history.test-svc.escrow is being built"));
      REQUIRE(blocks < 100);
      expect(testService.to<TestService>().sendString("block " + std::to_string(blocks)).trace());
      chain.finishBlock();
   }
   std::cout << "the group's two indexes of 8000 rows were built in " << blocks << " blocks"
             << std::endl;
   CHECK(blocks >= 2 * 8000 / 1000);
   CHECK(blocks <= 2 * 8000 / 1000 + 5);
   // the same declaration again: nothing; another under the name: refused
   expect(declare("any_address", addressMembers, 0).trace());
   CHECK(declare("any_address", {{2, 3, 6, 8}}, 0).failed("is declared, with other columns"));
   CHECK(declare("any_address", addressMembers, 1).failed("is declared, with other columns"));
   // the rest of the rows: indexed as they arrive
   expect(testService.to<TestService>().fillEscrow(8000, n - 8000).trace());
   chain.finishBlock();

   // ---- the address's rows of token 1: from side, to side, both (once) ----
   const auto want = expectedEscrow(true, n, at(addr, 1));
   {
      std::size_t fromOnly = 0, toOnly = 0, both = 0;
      for (std::uint32_t i = 0; i < n; ++i)
      {
         const auto row = TestService::escrowRow(i);
         if (row.token_id != 1)
            continue;
         const bool f = fromOf(row) == addr, t = toOf(row) == addr;
         fromOnly += f && !t;
         toOnly += t && !f;
         both += f && t;
      }
      REQUIRE(fromOnly > 1000);
      REQUIRE(toOnly > 1000);
      REQUIRE(both > 500);
      REQUIRE(want.size() == fromOnly + toOnly + both);
   }
   explain(chain, cols + whereAddress(addr, "1") + page);
   {
      // every one of them, each once, in order, and no other row read
      auto got = ask(chain, cols + whereAddress(addr, "1") + desc + "4000");
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) == want);
      CHECK(got.visited == want.size());
      auto oldest = ask(chain, cols + whereAddress(addr, "1") + asc + "4000");
      REQUIRE(oldest.status == HttpStatus::ok);
      CHECK(memos(oldest) == expectedEscrow(false, n, at(addr, 1)));
      CHECK(oldest.visited == want.size());
   }
   // a page, either way: its rows read and no more
   {
      auto got = ask(chain, cols + whereAddress(addr, "1") + page);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) == expectedEscrow(true, 26, at(addr, 1)));
      CHECK(got.visited == 26);
      auto oldest = ask(chain, cols + whereAddress(addr, "1") + asc + "26");
      REQUIRE(oldest.status == HttpStatus::ok);
      CHECK(memos(oldest) == expectedEscrow(false, 26, at(addr, 1)));
      CHECK(oldest.visited == 26);
   }
   // The address in another token; the address with no tag; and each of
   // the addresses that have three of its four parts: their own rows
   {
      auto got = ask(chain, cols + whereAddress(addr, "2") + desc + "4000");
      REQUIRE(got.status == HttpStatus::ok);
      const auto token2 = expectedEscrow(true, n, at(addr, 2));
      REQUIRE(token2.size() > 1000);
      CHECK(memos(got) == token2);
      CHECK(got.visited == token2.size());
      auto noTag = addr;
      noTag.tag  = "";
      got        = ask(chain, cols + whereAddress(noTag, "1") + desc + "4000");
      REQUIRE(got.status == HttpStatus::ok);
      const auto untagged = expectedEscrow(true, n, at(noTag, 1));
      REQUIRE(untagged.size() > 20);
      REQUIRE(untagged.size() < 100);
      CHECK(memos(got) == untagged);
      CHECK(got.visited == untagged.size());
      for (std::uint32_t j = 0; j < 4; ++j)
      {
         const auto near = TestService::nearAddress(j);
         got             = ask(chain, cols + whereAddress(near, "1") + desc + "4000");
         INFO(j << ": " << got.body);
         REQUIRE(got.status == HttpStatus::ok);
         const auto theirs = expectedEscrow(true, n, at(near, 1));
         REQUIRE(theirs.size() > 100);
         CHECK(memos(got) == theirs);
         CHECK(got.visited == theirs.size());
         for (const auto& memo : theirs)
            CHECK(std::ranges::find(want, memo) == want.end());
      }
   }
   // An address that is in no row, and values no column has
   for (const std::string where : {
            whereAddress({AccountNumber{"bank"}, AccountNumber{"carol"}, 1, addr.tag}, "1"),
            whereAddress(addr, "3"),
            whereAddress(addr, "-1"),
            whereAddress(addr, "NULL"),
            "any_address_0 = 'bank' AND any_address_1 = 'alice' AND any_address_2 = 256 AND "
            "any_address_3 = '" + addr.tag + "' AND token_id = 1",
            "any_address_0 = 'bank' AND any_address_1 = 'alice' AND any_address_2 = 'x' AND "
            "any_address_3 = '" + addr.tag + "' AND token_id = 1",
            "any_address_0 = 'bank' AND any_address_1 = 'alice' AND any_address_2 = NULL AND "
            "any_address_3 = '" + addr.tag + "' AND token_id = 1",
            "any_address_0 = 'Not A Name' AND any_address_1 = 'alice' AND any_address_2 = 1 AND "
            "any_address_3 = '" + addr.tag + "' AND token_id = 1",
            "any_address_0 = 7 AND any_address_1 = 'alice' AND any_address_2 = 1 AND "
            "any_address_3 = '" + addr.tag + "' AND token_id = 1",
            std::string("any_address_0 = 'bank' AND any_address_1 = 'alice' AND "
                        "any_address_2 = 1 AND any_address_3 = 5 AND token_id = 1"),
        })
   {
      auto got = ask(chain, cols + where + page);
      INFO(where << ": " << got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(got.rows.empty());
      CHECK(got.visited == 0);
   }
   // The values as parameters are texts: a text that is a number is that
   // number where the component is an integer. And SQL's row value: the
   // same condition, the same plan
   {
      auto got = ask(chain, cols + "any_address_0 = 'bank' AND any_address_1 = 'alice' AND "
                                   "any_address_2 = '1' AND any_address_3 = '" + addr.tag +
                                "' AND token_id = 1" + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) == expectedEscrow(true, 26, at(addr, 1)));
      CHECK(got.visited == 26);
      got = ask(chain,
                cols + "(any_address_0, any_address_1, any_address_2, any_address_3) = ('bank', "
                       "'alice', 1, '" + addr.tag + "') AND token_id = 1" + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) == expectedEscrow(true, 26, at(addr, 1)));
      CHECK(got.visited == 26);
   }
   // What else the query says only leaves rows out of those
   {
      auto got = ask(chain, cols + whereAddress(addr, "1") + " AND c = 'bank'" + desc + "4000");
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) == expectedEscrow(true, n, [&](const EscrowRow& row)
                                         { return at(addr, 1)(row) && toOf(row) == addr; }));
      CHECK(got.visited == want.size());
   }

   // ---- pages that follow one another, either way ----
   {
      const std::string          where = cols + whereAddress(addr, "1");
      std::vector<std::string>   newestFirst;
      std::vector<std::uint64_t> ids;
      std::string                before;
      for (int p = 0; p < 5; ++p)
      {
         auto got = ask(chain, where + before + desc + "10");
         INFO(got.body);
         REQUIRE(got.status == HttpStatus::ok);
         REQUIRE(got.rows.size() == 10);
         CHECK(got.visited == 10);
         for (const auto& row : got.rows)
         {
            newestFirst.push_back(row.memo);
            ids.push_back(row.rowid);
         }
         before = " AND ROWID < " + std::to_string(got.rows.back().rowid);
      }
      CHECK(newestFirst == std::vector<std::string>(want.begin(), want.begin() + 50));
      for (std::size_t i = 1; i < ids.size(); ++i)
         CHECK(ids[i] < ids[i - 1]);
      std::vector<std::string> oldestFirst;
      std::string              after = " AND ROWID >= " + std::to_string(ids.back());
      for (int p = 0; p < 5; ++p)
      {
         auto got = ask(chain, where + after + asc + "10");
         INFO(got.body);
         REQUIRE(got.status == HttpStatus::ok);
         REQUIRE(got.rows.size() == 10);
         CHECK(got.visited == 10);
         for (const auto& row : got.rows)
            oldestFirst.push_back(row.memo);
         after = " AND ROWID > " + std::to_string(got.rows.back().rowid);
      }
      CHECK(oldestFirst == std::vector<std::string>(newestFirst.rbegin(), newestFirst.rend()));
      auto between = ask(chain, where + " AND ROWID < " + std::to_string(ids[10]) +
                                    " AND ROWID > " + std::to_string(ids[20]) + page);
      REQUIRE(between.status == HttpStatus::ok);
      CHECK(memos(between) ==
            std::vector<std::string>(newestFirst.begin() + 11, newestFirst.begin() + 20));
      CHECK(between.visited == 9);
      auto one = ask(chain, where + " AND ROWID = " + std::to_string(ids[7]) + page);
      REQUIRE(one.status == HttpStatus::ok);
      CHECK(memos(one) == std::vector<std::string>{newestFirst[7]});
      CHECK(one.visited == 1);
   }

   // ---- asked any other way: refused, and says how it is asked ----
   for (const std::string where : {
            // a component missing
            std::string("any_address_0 = 'bank' AND any_address_1 = 'alice' AND any_address_2 = 1 "
                        "AND token_id = 1"),
            // no second column
            "any_address_0 = 'bank' AND any_address_1 = 'alice' AND any_address_2 = 1 AND "
            "any_address_3 = '" + addr.tag + "'",
            // not an equality
            "any_address_0 = 'bank' AND any_address_1 = 'alice' AND any_address_2 > 0 AND "
            "any_address_3 = '" + addr.tag + "' AND token_id = 1",
            "any_address_0 = 'bank' AND any_address_1 = 'alice' AND any_address_2 = 1 AND "
            "any_address_3 = '" + addr.tag + "' AND token_id > 0",
        })
   {
      auto got = ask(chain, cols + where + page);
      INFO(where << ": " << got.body);
      CHECK(refused(got, "are asked all together, each with =, and with token_id = a value"));
   }

   // ---- a row whose values are more than a group's key has ----
   // 88 bytes: two accounts (16), a u8 (1), the tag (its length and 2),
   // the token (4): a tag of 65 characters is the longest
   const std::string longest(65, 'a');
   const std::string tooLong(66, 'a');
   const auto bank = AccountNumber{"bank"}, alice = AccountNumber{"alice"},
              carol = AccountNumber{"carol"};
   expect(testService.to<TestService>()
              .sendEscrow(1, bank, alice, carol, carol, 1, 0, longest, "", "longest")
              .trace());
   // (on the to side, and the from side is the test's address: that
   // member's index has the row)
   expect(testService.to<TestService>()
              .sendEscrow(1, bank, alice, bank, alice, 1, 1, addr.tag, tooLong, "too long")
              .trace());
   chain.finishBlock();
   {
      auto got = ask(chain, cols + whereAddress({bank, alice, 1, longest}, "1") + page);
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) == std::vector<std::string>{"longest"});
      CHECK(got.visited == 1);
      // The row is not in the index, and the query for its exact value is
      // refused: it is not answered with the row missing
      got = ask(chain, cols + whereAddress({bank, alice, 1, tooLong}, "1") + page);
      INFO(got.body);
      CHECK(refused(got, "are more than 88 bytes in a key"));
      // Another address is asked as before, and has the row where it is
      // on the other side
      got = ask(chain, cols + whereAddress(addr, "1") + desc + "3");
      INFO(got.body);
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) == std::vector<std::string>{"too long", want[0], want[1]});
      CHECK(got.visited == 3);
      // and the row is a row of the table as any other
      got = ask(chain, cols + "ROWID > 0 ORDER BY ROWID DESC LIMIT 1");
      REQUIRE(got.status == HttpStatus::ok);
      CHECK(memos(got) == std::vector<std::string>{"too long"});
   }
   // any_account knows nothing of this table (no account column has an
   // index of its own), as before
   {
      auto got = ask(chain, cols + "any_account = 'alice'" + page);
      CHECK(got.status != HttpStatus::ok);
   }
}

// A group declared before the table has a row is ready once the request is
// taken up (by the next block that has history events), and the rows are
// indexed as they arrive. What the two more keys of each row cost is told
// (not checked: it is the machine's time, and of the whole of emitting,
// storing and indexing a row in this tester): with no index but the rows,
// with the group alone, with the eight indexes tokens asks for today (four
// account columns, and each with the token), and with those and the group.
TEST_CASE("events: a group declared at the start; what its indexes cost")
{
   const char* const what[4] = {"no index", "the group", "the eight of today",
                                "the eight and the group"};
   double            seconds[4] = {};
   const MethodNumber escrow{"escrow"};
   for (int config = 0; config < 4; ++config)
   {
      const bool withGroup = config & 1, withEight = config & 2;
      DefaultTestChain chain;
      auto testService = chain.from(chain.addService<TestService>("Events-TestService.wasm"));
      expect(testService.to<Packages>().setSchema(ServiceSchema::make<TestService>()).trace());
      if (withEight)
         for (std::uint8_t column : {2, 3, 4, 5})
         {
            expect(testService.to<Events>()
                       .addIndex(EventDb::historyEvent, TestService::service, escrow, column)
                       .trace());
            expect(testService.to<Events>()
                       .addCompositeIndex(EventDb::historyEvent, TestService::service, escrow,
                                          column, 0)
                       .trace());
         }
      if (withGroup)
         expect(testService.to<Events>()
                    .addGroupIndex(EventDb::historyEvent, TestService::service, escrow,
                                   "any_address", addressMembers, 0)
                    .trace());
      chain.finishBlock();
      const auto start = std::chrono::steady_clock::now();
      fillEscrow(chain, testService);
      seconds[config] =
          std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
      const std::string cols =
          R"(SELECT ROWID AS rowid, memo FROM "history.test-svc.escrow" WHERE )";
      const std::string page = " ORDER BY ROWID DESC LIMIT 26";
      const auto        addr = TestService::escrowAddress();
      if (withGroup)
      {
         auto got = ask(chain, cols + whereAddress(addr, "1") + page);
         INFO(got.body);
         REQUIRE(got.status == HttpStatus::ok);
         CHECK(memos(got) == expectedEscrow(true, 26, at(addr, 1)));
         CHECK(got.visited == 26);
      }
      // any_account is answered as it was, beside a group or without one
      if (withEight)
      {
         auto got = ask(chain, cols + "any_account = 'alice' AND token_id = 1" + page);
         INFO(got.body);
         REQUIRE(got.status == HttpStatus::ok);
         CHECK(memos(got) ==
               expectedEscrow(true, 26, [](const EscrowRow& row)
                              {
                                 const AccountNumber alice{"alice"};
                                 return row.token_id == 1 && (row.a == alice || row.b == alice ||
                                                              row.c == alice || row.d == alice);
                              }));
         CHECK(got.visited == 26);
      }
   }
   const auto n = TestService::escrowRows;
   for (int config = 0; config < 4; ++config)
      std::cout << "escrow: " << n << " rows emitted, stored and indexed with " << what[config]
                << ": " << seconds[config] * 1e6 / n << " us a row" << std::endl;
}

// A FIRST EVENT MAY COME FROM A CONTEXT THAT MAY NOT ALLOCATE (the billing
// service settling a transaction: gofractally/psibase#2404, where a payer's
// standing order made a settlement emit the chain's first merkle event and
// the transaction failed on the row that event made). So every row this
// service makes on a first emit is there after `init`: the number of the
// next event, for the merkle events and for the history events. A first
// event then changes a row; it makes none.
TEST_CASE("events: a first event makes no row: init made them")
{
   DefaultTestChain chain;
   // EventNumberTable is the service's table 1 (EventsTables.hpp), keyed by the event database.
   auto next = [&](EventDb db)
   {
      return chain.kvGet<EventNumberRecord>(
          psibase::DbId::service,
          std::tuple{Events::service, std::uint16_t{1}, std::uint8_t{0}, db});
   };
   auto merkle = next(EventDb::merkleEvent);
   REQUIRE(!!merkle);
   CHECK(merkle->nextEventNumber == 1);
   REQUIRE(!!next(EventDb::historyEvent));

   // A MERKLE EVENT IS NOT EMITTED HERE ANY MORE: a service emits one with
   // `merkle.emit`, which hands this service the leaf (`merkleLeaf`). An
   // ordinary account that asks this service for one is refused, and the
   // row is as `init` made it.
   auto alice = chain.from(chain.addAccount("alice"));
   CHECK(alice.to<Events>()
             .event(EventDb::merkleEvent, MethodNumber{"first"}, std::vector<char>{})
             .failed("a merkle event is emitted with merkle.emit"));
   CHECK(next(EventDb::merkleEvent)->nextEventNumber == 1);
   // Nor can it put a leaf under the block's root itself.
   CHECK(alice.to<Events>().merkleLeaf(Checksum256{}).failed("wrong sender"));
}

// A column is named as its event's member is, whatever SQL makes of the
// name: a word it reserves (order, group, index), or text that would end
// the declaration of the table. And of a table that cannot be declared at
// all, a query is told which event and why, not only "no such table".
namespace
{
   struct Reserved
   {
      std::uint32_t order = 0;
      std::string   group;
      AccountNumber index;
      REFLECT_EVENT(Reserved, order, group, index)
   };
   // The members of a history event's argument list, as the schema names them
   std::vector<psio::schema_types::Member>& eventMembers(ServiceSchema&     schema,
                                                         const std::string& event)
   {
      namespace st      = psio::schema_types;
      st::AnyType* type = &schema.history.at(event).type;
      while (auto* named = std::get_if<st::Type>(&type->value))
      {
         auto pos = std::ranges::find(schema.types.types, named->type, &st::Member::name);
         REQUIRE(pos != schema.types.types.end());
         type = pos->type.get();
      }
      if (auto* object = std::get_if<st::Object>(&type->value))
         return object->members;
      return std::get<st::Struct>(type->value).members;
   }
   std::string text(const HttpReply& reply)
   {
      return std::string(reply.body.begin(), reply.body.end());
   }
}  // namespace

TEST_CASE("events: a column named as a reserved word of SQL is a column like any other")
{
   DefaultTestChain chain;
   auto testService = chain.from(chain.addService<TestService>("Events-TestService.wasm"));
   auto schema      = ServiceSchema::make<TestService>();
   expect(testService.to<Packages>().setSchema(schema).trace());

   const auto bob = AccountNumber{"bob"}, alice = AccountNumber{"alice"},
              carol = AccountNumber{"carol"};
   const std::vector<Reserved> all{{2, "b", bob}, {1, "a", alice}, {3, "a", carol}};
   for (const auto& row : all)
      expect(testService.to<TestService>().sendReserved(row.order, row.group, row.index).trace());

   const std::string table = R"("history.test-svc.reserved")";
   using Rows              = std::vector<Reserved>;
   auto readBack           = [&]
   {
      // Every column, by * and by name: a query quotes a reserved word, as
      // in any SQL
      CHECK(query<Reserved>(chain, "SELECT * FROM " + table + " ORDER BY ROWID") == all);
      CHECK(query<Reserved>(chain, R"(SELECT "order", "group", "index" FROM )" + table +
                                       " ORDER BY ROWID") == all);
      // and each of them in a condition and in an order
      CHECK(query<Reserved>(chain, "SELECT * FROM " + table +
                                       R"( WHERE "order" >= 2 ORDER BY "order" DESC)") ==
            Rows{all[2], all[0]});
      CHECK(query<Reserved>(chain, "SELECT * FROM " + table +
                                       R"( WHERE "group" = 'a' ORDER BY "order")") ==
            Rows{all[1], all[2]});
      CHECK(query<Reserved>(chain, "SELECT * FROM " + table + R"( WHERE "index" = 'carol')") ==
            Rows{all[2]});
   };
   // from the rows,
   readBack();
   // and from an index over each of the three
   for (std::uint8_t column = 0; column < 3; ++column)
      expect(testService.to<Events>()
                 .addIndex(EventDb::historyEvent, TestService::service, MethodNumber{"reserved"},
                           column)
                 .trace());
   chain.finishBlock();
   readBack();

   // The same service under another account, with a schema that names the
   // members of the event otherwise, and the same three rows. (A schema's
   // members are not renamed once it is set, so each naming has an account.)
   auto another = [&](const char* account, const std::vector<std::string>& names)
   {
      const auto id      = chain.addService(AccountNumber{account}, "Events-TestService.wasm");
      auto       renamed = ServiceSchema::make<TestService>(id);
      auto&      members = eventMembers(renamed, "reserved");
      REQUIRE(members.size() == names.size());
      for (std::size_t i = 0; i < names.size(); ++i)
         members[i].name = names[i];
      expect(chain.from(id).to<Packages>().setSchema(renamed).trace());
      for (const auto& row : all)
         expect(TestChain::ServiceUser<TestService>(chain, id, id, {})
                    .sendReserved(row.order, row.group, row.index)
                    .trace());
      return "\"history." + std::string(account) + ".reserved\"";
   };

   // Names that are not words at all: a quote inside one, the text of two
   // columns, and one more reserved word
   {
      const auto quoted = another("quoted", {R"(say "hi")", "x INTEGER, y", "select"});

      auto star = chain.http(makeQuery("SELECT * FROM " + quoted + R"( WHERE "say ""hi""" = 1)"));
      INFO(text(star));
      CHECK(star.status == HttpStatus::ok);
      CHECK(text(star) == R"([{"say \"hi\"":1,"x INTEGER, y":"a","select":"alice"}])");

      auto named = chain.http(makeQuery(R"(SELECT "select", "x INTEGER, y", "say ""hi""" FROM )" +
                                        quoted + R"( WHERE "x INTEGER, y" = 'a' ORDER BY ROWID)"));
      INFO(text(named));
      CHECK(named.status == HttpStatus::ok);
      CHECK(text(named) == R"([{"select":"alice","x INTEGER, y":"a","say \"hi\"":1},)"
                           R"({"select":"carol","x INTEGER, y":"a","say \"hi\"":3}])");
   }

   // A table SQL cannot have: two columns with one name (it compares names
   // without regard to case), or a column with the name of the hidden one
   // every event table has. A query of it is refused with the event's name
   // and what is wrong with the declaration.
   for (const auto& [account, name] : std::vector<std::pair<const char*, std::string>>{
            {"samename", "Order"}, {"hidden", "any_account"}})
   {
      const auto broken = another(account, {"order", name, "index"});
      const auto event  = broken.substr(1, broken.size() - 2);

      auto got = chain.http(makeQuery("SELECT * FROM " + broken));
      INFO(text(got));
      CHECK(got.status != HttpStatus::ok);
      CHECK(text(got).find("no such table: " + event) != std::string::npos);
      CHECK(text(got).find("the table of the event " + event +
                           " cannot be declared: duplicate column name: " + name) !=
            std::string::npos);
      // Only a statement that needs the table: its name in a string is a string
      CHECK(query<Str>(chain, "SELECT '" + broken + "' AS s") == std::vector<Str>{{broken}});
   }
}
