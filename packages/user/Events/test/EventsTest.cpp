#include <services/user/Events.hpp>
#include <services/user/REvents.hpp>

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

TEST_CASE("events: a wallet's history query comes to the rows it returns, not to the table")
{
   DefaultTestChain chain;
   auto testService = chain.from(chain.addService<TestService>("Events-TestService.wasm"));
   expect(testService.to<Packages>().setSchema(ServiceSchema::make<TestService>()).trace());
   const MethodNumber activity{"activity"};
   // token_id, kind, a, b, c, d: the four account columns are indexed, as
   // tokens2 indexes them, and the token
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
