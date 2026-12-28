// Index events as an index thread runs them (psibase/IndexThreads.hpp):
// what each event of a block comes to and the gas it uses, held to the
// vectors the Rust node writes from its own run of the same cases
// (rust/node/psinode-native/tests/data/index-event-vectors.txt; the Rust
// test index_event_vectors, tests/index_vectors.rs). Then what the thread
// does around the events, which no vector can say: the record of failed
// events on the node that produces a block and on one that follows, the
// table of failed events and its removals, a failure that is the node's
// own, the end of the block and the root.

#include <catch2/catch_all.hpp>

#include <psibase/BlockContext.hpp>
#include <psibase/CpuAccounting.hpp>
#include <psibase/IndexThreads.hpp>
#include <psibase/Socket.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/crypto.hpp>
#include <psibase/nativeTables.hpp>
#include <psio/pssz.hpp>
#include <psio/key.hpp>
#include <psizam/utils.hpp>
#include <psizam/wasmtime_backend.hpp>

#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <functional>
#include <map>
#include <memory>
#include <new>
#include <optional>
#include <span>
#include <stdexcept>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

#include "TempDirectory.hpp"

using namespace psibase;

namespace
{
   const AccountNumber service{"idxvec"};
   const AccountNumber emitter{"emitter"};
   constexpr BlockNum  blockNum = 7;
   const BlockTime     blockTime{seconds32(1'700'000'000)};
   constexpr auto      minute = std::chrono::minutes{1};

   const bool registered = []
   {
      ExecutionContext::registerHostFunctions();
      return true;
   }();

   // A key as the bytes of a row's key
   template <typename T>
   std::vector<char> keyOf(const T& value)
   {
      const auto key = psio::to_key(value);
      return std::vector<char>(key.begin(), key.end());
   }

   std::vector<char> unhex(const std::string& text)
   {
      if (text == "-")
         return {};
      REQUIRE(text.size() % 2 == 0);
      auto digit = [](char c) -> int
      {
         if (c >= '0' && c <= '9')
            return c - '0';
         if (c >= 'a' && c <= 'f')
            return c - 'a' + 10;
         FAIL("not a hexadecimal digit");
         return 0;
      };
      std::vector<char> result(text.size() / 2);
      for (std::size_t i = 0; i < result.size(); ++i)
         result[i] = static_cast<char>(digit(text[2 * i]) * 16 + digit(text[2 * i + 1]));
      return result;
   }

   // One line of the file
   struct Line
   {
      std::string                      name;
      std::uint32_t                    number = 0;
      std::uint32_t                    thread = 0;
      std::string                      code;
      std::vector<char>                key;
      std::optional<std::vector<char>> value;
      std::uint64_t                    gas = 0;
      std::string                      outcome;
      std::uint64_t                    used = 0;
   };

   std::vector<Line> readVectors()
   {
      std::ifstream in(PSIBASE_INDEX_EVENT_VECTORS);
      REQUIRE(in.good());
      std::vector<Line> result;
      std::string       text;
      while (std::getline(in, text))
      {
         if (text.empty() || text[0] == '#')
            continue;
         std::vector<std::string> f{""};
         for (char c : text)
            if (c == '\t')
               f.emplace_back();
            else
               f.back() += c;
         INFO(text.substr(0, 80));
         REQUIRE(f.size() == 9);
         Line line;
         line.name   = f[0];
         line.number = static_cast<std::uint32_t>(std::stoul(f[1]));
         line.thread = static_cast<std::uint32_t>(std::stoul(f[2]));
         line.code   = f[3];
         line.key    = unhex(f[4]);
         if (f[5] != "none")
            line.value = unhex(f[5]);
         line.gas     = std::stoull(f[6]);
         line.outcome = f[7];
         if (line.outcome == "ends")
            line.used = std::stoull(f[8]);
         else
            REQUIRE(f[8].empty());
         result.push_back(std::move(line));
      }
      return result;
   }

   // The lines of each case, in the file's order
   std::vector<std::vector<Line>> cases(const std::vector<Line>& lines)
   {
      std::vector<std::vector<Line>> result;
      for (const auto& line : lines)
      {
         if (result.empty() || result.back().front().name != line.name)
            result.emplace_back();
         REQUIRE(line.number == result.back().size());
         result.back().push_back(line);
      }
      return result;
   }

   // A store with nothing in it but what a case puts there, and the index
   // work done on this thread.
   struct Bench
   {
      TempDirectory  directory;
      SharedDatabase database{directory.path / "db",
                              {64ull << 20, 64ull << 20, 64ull << 20, 64ull << 20}};
      WriterPtr        writer = database.createWriter();
      ConstRevisionPtr empty  = database.getHead();
      IndexPartition   partition{
          [this](bool metered)
          {
             auto context = std::make_unique<SystemContext>(
                 SystemContext{database, metered ? WasmCache::metered(16, nullptr) : WasmCache(16),
                               {}, std::make_shared<WatchdogManager>(),
                               std::make_shared<Sockets>(database)});
             context->trace = false;
             return context;
          }};

      // The state a case runs on: the code rows of the service and nothing
      // else. Every events database is empty. `code` as the file has it.
      ConstRevisionPtr state(const std::string& code)
      {
         Database             db{database, empty};
         auto                 session = db.startWrite(writer);
         std::vector<uint8_t> bytes;
         std::uint8_t         vmType    = 0;
         bool                 hasRecord = true;
         bool                 hasRow    = true;
         bool                 hasHash   = true;
         if (code == "no-account")
            hasRow = hasRecord = false;
         else if (code == "no-code")
            hasRecord = hasHash = false;
         else if (code == "no-record")
         {
            bytes     = {'g', 'o', 'n', 'e'};
            hasRecord = false;
         }
         else
         {
            auto hex = code;
            if (hex.starts_with("vmtype-"))
            {
               auto colon = hex.find(':');
               REQUIRE(colon != std::string::npos);
               vmType = static_cast<std::uint8_t>(std::stoul(hex.substr(7, colon - 7)));
               hex    = hex.substr(colon + 1);
            }
            auto raw = unhex(hex);
            bytes.assign(raw.begin(), raw.end());
         }
         // The record holds the bytes compressed, as any code row does
         // (also bytes that are no module: what is refused is running
         // them). The Rust twin: `state` of index_vectors.rs.
         std::optional<CodeByHashRow> stored;
         if (hasRecord)
            stored = codeRowOfModule(bytes, vmType, 1);
         const Checksum256 hash =
             !hasHash  ? Checksum256{}
             : stored  ? stored->codeHash
                       : sha256(reinterpret_cast<const char*>(bytes.data()), bytes.size());
         if (hasRow)
         {
            CodeRow row{.codeNum = service, .flags = 0, .codeHash = hash, .vmType = vmType,
                        .vmVersion = 1};
            db.kvPut(CodeRow::db, row.key(), row);
         }
         if (stored)
            db.kvPut(CodeByHashRow::db, stored->key(), *stored);
         return db.getModifiedRevision();
      }

      // The rows of the table of failed events of a thread's database in
      // `revision`, in key order
      std::vector<FailedIndexEventRow> failedRows(const ConstRevisionPtr& revision,
                                                  std::uint32_t           thread)
      {
         std::vector<FailedIndexEventRow> result;
         Database                         db{database, revision};
         auto                             session = db.startRead();
         const auto                       prefix  = keyOf(failedIndexEventPrefix());
         std::vector<char>                from    = prefix;
         while (auto found = db.kvGreaterEqualRaw(eventsDb(thread), from, prefix.size()))
         {
            result.push_back(psio::from_pssz<FailedIndexEventRow>(found->value));
            from.assign(found->key.begin(), found->key.end());
            from.push_back(0);
         }
         return result;
      }

      // How many rows a thread's database has in `revision`
      std::size_t rowCount(const ConstRevisionPtr& revision, std::uint32_t thread)
      {
         Database          db{database, revision};
         auto              session = db.startRead();
         std::size_t       count   = 0;
         std::vector<char> from;
         while (auto found = db.kvGreaterEqualRaw(eventsDb(thread), from, 0))
         {
            ++count;
            from.assign(found->key.begin(), found->key.end());
            from.push_back(0);
         }
         return count;
      }

      std::optional<std::vector<char>> row(const ConstRevisionPtr& revision,
                                           std::uint32_t           thread,
                                           std::span<const char>   key)
      {
         Database db{database, revision};
         auto     session = db.startRead();
         auto     found   = db.kvGetRaw(eventsDb(thread), key);
         if (!found)
            return std::nullopt;
         return std::vector<char>(found->begin(), found->end());
      }
   };

   IndexRequest request(std::uint32_t number, std::uint64_t gas = 10'000'000)
   {
      return IndexRequest{.eventNum = number,
                          .trxNum   = 0,
                          .emitter  = emitter,
                          .service  = service,
                          .gas      = gas,
                          .key      = {'k', '1'},
                          .value    = std::vector<char>{'h', 'e', 'l', 'l', 'o'}};
   }

   IndexBlock blockOn(const ConstRevisionPtr& base, bool producing = true)
   {
      // (a block's record is not copied: made where it is returned to)
      return IndexBlock{
          .blockNum = blockNum, .time = blockTime, .producing = producing, .base = base};
   }

   // The module of a case of the file, by its name
   std::string moduleOf(const std::vector<Line>& lines, std::string_view name)
   {
      for (const auto& line : lines)
         if (line.name == name)
            return line.code;
      FAIL("the vectors have no case " << name);
      return {};
   }

   std::string hexOf(std::span<const std::uint8_t> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       result;
      for (auto b : bytes)
      {
         result += digits[b >> 4];
         result += digits[b & 15];
      }
      return result;
   }

   bool startsWith(const std::optional<std::string>& text, std::string_view prefix)
   {
      return text && text->starts_with(prefix);
   }
}  // namespace

TEST_CASE("Index events come to what the Rust node's vectors say", "[index-events][vectors]")
{
   REQUIRE(registered);
   const auto lines = readVectors();
   // (the file as this test was written against it; a file that grows is
   // run whole)
   REQUIRE(lines.size() >= 185);
   Bench       bench;
   std::size_t ends = 0, fails = 0;
   for (const auto& events : cases(lines))
   {
      const auto& first = events.front();
      INFO("case " << first.name);
      const auto                                         state = bench.state(first.code);
      std::vector<std::pair<std::uint32_t, IndexRequest>> requests;
      for (const auto& line : events)
      {
         REQUIRE(line.thread == first.thread);
         REQUIRE(line.code == first.code);
         requests.push_back({line.thread, IndexRequest{.eventNum = line.number,
                                                       .trxNum   = 0,
                                                       .emitter  = emitter,
                                                       .service  = service,
                                                       .gas      = line.gas,
                                                       .key      = line.key,
                                                       .value    = line.value}});
      }
      // (twice: the same again, with the module compiled by now)
      for (int round = 0; round < 2; ++round)
      {
         INFO("round " << round);
         std::vector<IndexSample> samples;
         std::optional<std::string> nodeFailed;
         try
         {
            samples = bench.partition.trial(state, blockNum, blockTime, requests);
         }
         catch (const std::exception& e)
         {
            nodeFailed = e.what();
         }
         if (nodeFailed)
         {
            INFO(*nodeFailed);
            for (const auto& line : events)
               CHECK(line.outcome == "node");
            continue;
         }
         REQUIRE(samples.size() == events.size());
         for (std::size_t i = 0; i < events.size(); ++i)
         {
            INFO("event " << i);
            const auto& line = events[i];
            CHECK(samples[i].eventNum == line.number);
            CHECK(samples[i].gasStated == line.gas);
            if (line.outcome == "ends")
            {
               CHECK(!samples[i].failed);
               CHECK(samples[i].gasUsed == line.used);
               ends += round == 0;
            }
            else
            {
               CHECK(line.outcome == "fails");
               CHECK(samples[i].failed);
               fails += round == 0;
            }
         }
      }
   }
   // (every line was one or the other)
   CHECK(ends + fails == lines.size());
   // (the file as the refusal of every call left it, aa5def4e25: 86 and 99)
   CHECK(ends >= 86);
   CHECK(fails >= 99);
}

TEST_CASE("The node that produces a block marks the events that fail and keeps their rows",
          "[index-events][record]")
{
   REQUIRE(registered);
   const auto lines = readVectors();
   Bench      bench;
   const auto state = bench.state(moduleOf(lines, "fails-trap-unreachable"));
   auto       block = blockOn(state);
   // (numbers in two words of the record)
   std::vector<IndexRequest> requests{request(3), request(70, 5'000)};
   requests[1].value.reset();
   requests[1].key = {'k', '2'};
   auto result      = bench.partition.runRequests(3, block, requests);
   INFO(result.invalid.value_or("(valid)"));
   CHECK(!result.invalid);
   CHECK(result.thread == 3);
   CHECK(result.events == 2);
   CHECK(result.failed == 2);
   // An instance for each: the instance of a failed event is not used again
   CHECK(result.instances == 2);
   CHECK(!result.root);
   CHECK(block.failed.test(3));
   CHECK(block.failed.test(70));
   CHECK(!block.failed.test(0));
   CHECK(!block.failed.test(4));
   CHECK(block.failed.words(71) ==
         std::vector<std::uint64_t>{std::uint64_t{1} << 3, std::uint64_t{1} << 6});
   REQUIRE(result.samples.size() == 2);
   CHECK(result.samples[0].failed);
   CHECK(result.samples[1].failed);
   // One row for each bit, in the database the requests were for, and in
   // no other
   REQUIRE(result.revision);
   auto rows = bench.failedRows(result.revision, 3);
   REQUIRE(rows.size() == 2);
   CHECK(rows[0] == FailedIndexEventRow{.blockNum  = blockNum,
                                        .blockTime = blockTime,
                                        .eventNum  = 3,
                                        .service   = service,
                                        .emitter   = emitter,
                                        .key       = {'k', '1'},
                                        .value     = std::vector<char>{'h', 'e', 'l', 'l', 'o'},
                                        .gas       = 10'000'000});
   CHECK(rows[1] == FailedIndexEventRow{.blockNum  = blockNum,
                                        .blockTime = blockTime,
                                        .eventNum  = 70,
                                        .service   = service,
                                        .emitter   = emitter,
                                        .key       = {'k', '2'},
                                        .value     = std::nullopt,
                                        .gas       = 5'000});
   CHECK(bench.failedRows(result.revision, 1).empty());
   CHECK(bench.failedRows(result.revision, 2).empty());
   // The write log: the rows' keys, in the order written
   Database::WriteLog expected{{DbId::events3, keyOf(failedIndexEventKey(blockNum, 3))},
                               {DbId::events3, keyOf(failedIndexEventKey(blockNum, 70))}};
   CHECK(result.log == expected);
   // The state the block was built on is as it was
   CHECK(bench.failedRows(state, 3).empty());
}

TEST_CASE("An event that ends keeps what it wrote, and one that fails keeps nothing",
          "[index-events][record]")
{
   REQUIRE(registered);
   const auto lines = readVectors();
   Bench      bench;
   // The service's own rows, which it has through handle 0: its own
   // account as a key, then the key the service gave
   auto rowKey = keyOf(service);
   rowKey.push_back('k');
   rowKey.push_back('1');
   {
      const auto state  = bench.state(moduleOf(lines, "kvPut-2-5"));
      auto       block  = blockOn(state);
      auto       result = bench.partition.runRequests(2, block, std::vector{request(0)});
      INFO(result.invalid.value_or("(valid)"));
      CHECK(!result.invalid);
      CHECK(result.failed == 0);
      CHECK(!block.failed.test(0));
      REQUIRE(result.revision);
      CHECK(bench.row(result.revision, 2, rowKey) ==
            std::vector<char>{'h', 'e', 'l', 'l', 'o'});
      CHECK(!bench.row(result.revision, 3, rowKey));
      CHECK(result.log == Database::WriteLog{{DbId::events2, rowKey}});
      CHECK(result.instances == 1);
      CHECK(result.gasUsed == result.samples.at(0).gasUsed);
      CHECK(result.gasUsed > 5'000);
   }
   {
      // The same service with less gas than the put costs (the gas the
      // vector of that name states): the put is not made, and nothing of
      // the event is in the database
      const auto state  = bench.state(moduleOf(lines, "fails-out-of-gas-in-a-host-call"));
      auto       block  = blockOn(state);
      auto       result = bench.partition.runRequests(2, block, std::vector{request(0, 5'000)});
      INFO(result.invalid.value_or("(valid)"));
      CHECK(!result.invalid);
      CHECK(result.failed == 1);
      CHECK(block.failed.test(0));
      REQUIRE(result.revision);
      CHECK(!bench.row(result.revision, 2, rowKey));
      CHECK(bench.failedRows(result.revision, 2).size() == 1);
      CHECK(result.log ==
            Database::WriteLog{{DbId::events2, keyOf(failedIndexEventKey(blockNum, 0))}});
      // All its gas is gone
      CHECK(result.samples.at(0).gasUsed == 5'000);
   }
   {
      // An event that wrote and then failed: the service that makes the
      // same put twice, with gas for the first and not for the second.
      // What it wrote is gone with it, from the database and from the log
      std::uint64_t one = 0, two = 0;
      for (const auto& line : lines)
      {
         if (line.name == "kvPut-2-5")
            one = line.used;
         if (line.name == "kvPut-twice")
            two = line.used;
      }
      REQUIRE(one != 0);
      REQUIRE(two > one + 200);
      const auto gas    = one + 100;
      const auto state  = bench.state(moduleOf(lines, "kvPut-twice"));
      auto       block  = blockOn(state);
      auto       result = bench.partition.runRequests(2, block, std::vector{request(0, gas)});
      INFO(result.invalid.value_or("(valid)"));
      CHECK(!result.invalid);
      CHECK(result.failed == 1);
      CHECK(block.failed.test(0));
      REQUIRE(result.revision);
      CHECK(!bench.row(result.revision, 2, rowKey));
      CHECK(bench.failedRows(result.revision, 2).size() == 1);
      CHECK(bench.rowCount(result.revision, 2) == 1);
      CHECK(result.log ==
            Database::WriteLog{{DbId::events2, keyOf(failedIndexEventKey(blockNum, 0))}});
      CHECK(result.samples.at(0).gasUsed == gas);
   }
}

TEST_CASE("A node that follows holds a block to its record of failed events",
          "[index-events][record]")
{
   REQUIRE(registered);
   const auto lines   = readVectors();
   Bench      bench;
   const auto failing = bench.state(moduleOf(lines, "fails-trap-unreachable"));
   const auto ending  = bench.state(moduleOf(lines, "empty"));
   const std::vector<std::uint64_t> marks3{std::uint64_t{1} << 3};
   // Marked, and it fails here: the block is as its record says, and the
   // row is the producer's
   {
      auto block = blockOn(failing, false);
      block.failed.load(marks3);
      auto result = bench.partition.runRequests(3, block, std::vector{request(3)});
      INFO(result.invalid.value_or("(valid)"));
      CHECK(!result.invalid);
      CHECK(result.failed == 1);
      REQUIRE(result.revision);
      auto produced = blockOn(failing);
      auto theirs   = bench.partition.runRequests(3, produced, std::vector{request(3)});
      REQUIRE(theirs.revision);
      CHECK(bench.failedRows(result.revision, 3) == bench.failedRows(theirs.revision, 3));
      CHECK(result.log == theirs.log);
      CHECK(produced.failed.words(4) == marks3);
   }
   // It fails here and the record does not mark it
   {
      auto block  = blockOn(failing, false);
      auto result = bench.partition.runRequests(3, block, std::vector{request(3)});
      CHECK(startsWith(result.invalid,
                       "event 3 of the block is not in its record of failed events and failed in "
                       "index service idxvec here: "));
      // (a node that follows sets no bit)
      CHECK(!block.failed.test(3));
   }
   // The record marks it and it is indexed here
   {
      auto block = blockOn(ending, false);
      block.failed.load(marks3);
      auto result = bench.partition.runRequests(3, block, std::vector{request(3)});
      CHECK(result.invalid == "the block's record of failed events marks event 3 and index "
                              "service idxvec indexed it here");
   }
   // The record marks an event of the thread whose services cannot fail
   {
      auto block = blockOn(ending, false);
      block.failed.load(marks3);
      auto result = bench.partition.runRequests(1, block, std::vector{request(3, 0)});
      CHECK(result.invalid ==
            "the block's record of failed events marks event 3 of idxvec, which cannot fail");
   }
   // Neither marked nor failed: nothing to say
   {
      auto block  = blockOn(ending, false);
      auto result = bench.partition.runRequests(3, block, std::vector{request(3)});
      CHECK(!result.invalid);
      CHECK(result.failed == 0);
   }
}

TEST_CASE("A service that cannot fail and fails is logged, not marked", "[index-events][record]")
{
   REQUIRE(registered);
   const auto lines = readVectors();
   Bench      bench;
   const auto state = bench.state(moduleOf(lines, "thread-1-fails-trap"));
   for (bool producing : {true, false})
   {
      auto block  = blockOn(state, producing);
      auto result = bench.partition.runRequests(1, block, std::vector{request(0, 0), request(1, 0)});
      INFO(result.invalid.value_or("(valid)"));
      CHECK(!result.invalid);
      CHECK(result.events == 2);
      CHECK(result.failed == 2);
      CHECK(result.instances == 2);
      CHECK(!block.failed.test(0));
      CHECK(!block.failed.test(1));
      // Nothing was written: no row, no revision, no log
      CHECK(!result.revision);
      CHECK(result.log.empty());
      // No gas is counted on this thread
      CHECK(result.gasUsed == 0);
   }
}

TEST_CASE("A failure of the node is not the event's", "[index-events][node-failure]")
{
   REQUIRE(registered);
   const auto lines = readVectors();
   Bench      bench;
   // The kinds
   {
      Database db{bench.database, bench.empty};
      auto     of = [&](auto&& e) { return isNodeFailure(std::make_exception_ptr(e), db); };
      CHECK(of(EngineFailure{"x"}));
      CHECK(of(TimeoutException{}));
      CHECK(of(accounting::Cancelled{}));
      CHECK(of(TransactionDeferred{"x"}));
      CHECK(of(std::bad_alloc{}));
      CHECK(!of(std::runtime_error{"x"}));
      CHECK(!of(std::logic_error{"x"}));
   }
   // What a call into a service ends with, as the engine's wrapper throws
   // it and as the thread then sees it: the engine's own failure is told
   // from what the code is or did
   {
      namespace wt = psizam::wasmtime;
      auto engines = [](auto&& thrown)
      {
         try
         {
            try
            {
               throw thrown;
            }
            catch (...)
            {
               rethrowForIndexThread();
            }
         }
         catch (const EngineFailure&)
         {
            return true;
         }
         catch (...)
         {
            return false;
         }
      };
      CHECK(engines(wt::instantiation_error{"x"}));
      CHECK(engines(wt::compile_cancelled{"x"}));
      CHECK(engines(wt::error{"x"}));
      CHECK(!engines(wt::trap{wt::trap_kind::other, "x"}));
      CHECK(!engines(wt::host_memory_error{"x"}));
      CHECK(!engines(wt::error{"no callable export named called"}));
      CHECK(!engines(wt::error{"export called does not take the given arguments"}));
      CHECK(!engines(wt::error{"export called does not have the requested signature"}));
      // (a host function's)
      CHECK(!engines(std::runtime_error{"x"}));
   }
   const auto state = bench.state(moduleOf(lines, "kvPut-2-5"));
   // The engine fails under the second event (its own error, in the call
   // into the service): the thread stops there
   for (bool producing : {true, false})
   {
      auto block          = blockOn(state, producing);
      block.engineFailsAt = 1;
      auto result =
          bench.partition.runRequests(3, block, std::vector{request(0), request(1), request(2)});
      CHECK(result.invalid == "index thread 3 could not run: the engine failed (as a test asked)");
      CHECK(result.events == 2);
      CHECK(result.failed == 0);
      CHECK(!block.failed.test(1));
      CHECK(!result.revision);
      // (the event that ended before it is the only one measured)
      CHECK(result.samples.size() == 1);
   }
   // The store's failure under a read or a write of a row is marked on
   // the Database it was asked through, whichever call it was; nothing
   // else an event ends with is told from its own failure by a type
   {
      const std::vector<char> key{'k'};
      using Call = std::pair<const char*, std::function<void(Database&)>>;
      const std::vector<Call> calls{
          {"kvPutRaw", [&](Database& db) { db.kvPutRaw(DbId::events3, key, key); }},
          {"kvRemoveRaw", [&](Database& db) { db.kvRemoveRaw(DbId::events3, key); }},
          {"kvGetRaw", [&](Database& db) { db.kvGetRaw(DbId::events3, key); }},
          {"kvContains", [&](Database& db) { db.kvContains(DbId::events3, key); }},
          {"kvGreaterEqualRaw", [&](Database& db) { db.kvGreaterEqualRaw(DbId::events3, key, 0); }},
          {"kvLessThanRaw", [&](Database& db) { db.kvLessThanRaw(DbId::events3, key, 0); }},
          {"kvMaxRaw", [&](Database& db) { db.kvMaxRaw(DbId::events3, key); }},
      };
      for (const auto& [name, call] : calls)
      {
         INFO(name);
         Database db{bench.database, bench.empty};
         auto     session = db.startWrite(bench.writer);
         call(db);
         CHECK(!db.storeFailed());
         db.failNextStoreCall();
         CHECK_THROWS_AS(call(db), std::system_error);
         CHECK(db.storeFailed());
         // (once)
         CHECK_NOTHROW(call(db));
         // And an event that fails after it is the node's, whatever it
         // failed with
         CHECK(isNodeFailure(std::make_exception_ptr(std::runtime_error{"x"}), db));
      }
   }
   // The store fails under the second event: under the first row that is
   // read for it
   for (bool producing : {true, false})
   {
      auto block           = blockOn(state, producing);
      block.storageFailsAt = 1;
      auto result = bench.partition.runRequests(3, block, std::vector{request(0), request(1)});
      INFO(result.invalid.value_or("(valid)"));
      CHECK(startsWith(result.invalid,
                       "index thread 3 could not run: the store failed (as a test asked)"));
      CHECK(result.events == 2);
      CHECK(result.failed == 0);
      CHECK(!block.failed.test(1));
      CHECK(!result.revision);
      CHECK(result.samples.size() == 1);
   }
   // And under the first
   {
      auto block           = blockOn(state);
      block.storageFailsAt = 0;
      auto result          = bench.partition.runRequests(3, block, std::vector{request(0)});
      INFO(result.invalid.value_or("(valid)"));
      CHECK(startsWith(result.invalid, "index thread 3 could not run: the store failed"));
      CHECK(result.failed == 0);
      CHECK(!block.failed.test(0));
      CHECK(result.samples.empty());
   }
   // And the same block when the cause is gone
   {
      auto block  = blockOn(state);
      auto result = bench.partition.runRequests(3, block, std::vector{request(0)});
      INFO(result.invalid.value_or("(valid)"));
      CHECK(!result.invalid);
      CHECK(result.failed == 0);
      CHECK(result.revision);
   }
   // A thread that cannot have its context: no event is tried, and a
   // trial run says so by throwing
   {
      const std::vector<std::pair<std::uint32_t, IndexRequest>> none, one{{3, request(0)}};
      CHECK(bench.partition.trial(state, blockNum, blockTime, none).empty());
      IndexPartition without{[](bool) -> std::unique_ptr<SystemContext>
                             { throw std::runtime_error("no context to be had"); }};
      auto           block  = blockOn(state);
      auto           result = without.runRequests(3, block, std::vector{request(0)});
      CHECK(result.invalid == "index thread 3 could not run: no context to be had");
      CHECK(result.samples.empty());
      CHECK(!block.failed.test(0));
      CHECK_THROWS_WITH(without.trial(state, blockNum, blockTime, one),
                        "index thread 3 could not run: no context to be had");
      CHECK(without.trial(state, blockNum, blockTime, none).empty());
      IndexPartition null{[](bool) { return std::unique_ptr<SystemContext>{}; }};
      result = null.runRequests(3, block, std::vector{request(0)});
      CHECK(result.invalid ==
            "index thread 3 could not run: an index thread has no system context");
      // Gas is counted on threads 2 and 3 and not on thread 1: a context
      // whose module cache is the other kind is refused
      IndexPartition swapped{[&](bool metered)
                             {
                                return std::make_unique<SystemContext>(SystemContext{
                                    bench.database,
                                    metered ? WasmCache(16) : WasmCache::metered(16, nullptr),
                                    {},
                                    std::make_shared<WatchdogManager>(),
                                    std::make_shared<Sockets>(bench.database)});
                             }};
      result = swapped.runRequests(3, block, std::vector{request(0)});
      CHECK(result.invalid == "index thread 3 could not run: an index thread that counts gas "
                              "needs a metered module cache");
      result = swapped.runRequests(1, block, std::vector{request(0, 0)});
      CHECK(result.invalid == "index thread 1 could not run: the index thread of the services "
                              "that cannot fail counts no gas: its module cache is not a "
                              "metered one");
   }
   // A thread that is none
   {
      auto block  = blockOn(state);
      auto result = bench.partition.runRequests(0, block, std::vector{request(0)});
      CHECK(result.invalid == "index thread 0 could not run: not a thread of index requests");
      result = bench.partition.runRequests(4, block, std::vector{request(0)});
      CHECK(result.invalid == "index thread 4 could not run: not a thread of index requests");
   }
}

TEST_CASE("A block's index events may write more than a node keeps aside elsewhere",
          "[index-events][fold]")
{
   REQUIRE(registered);
   const auto lines = readVectors();
   Bench      bench;
   // Each event puts a value of maxValueSize (8 MiB) at the same key. What
   // is kept aside for a database grows with every put, whatever the key,
   // and past 256 MiB a node stores what it has for any other database. An
   // index thread's is stored at the end of the block: its events are each
   // in a database transaction of their own, and nothing is stored inside
   // one.
   const auto name  = "kvPut-value-of-maxValueSize";
   const auto state = bench.state(moduleOf(lines, name));
   std::uint64_t gas = 0;
   for (const auto& line : lines)
      if (line.name == name)
         gas = line.gas;
   REQUIRE(gas != 0);
   std::vector<IndexRequest> requests;
   for (std::uint32_t i = 0; i < 34; ++i)
      requests.push_back(request(i, gas));
   auto block  = blockOn(state);
   auto result = bench.partition.runRequests(3, block, requests);
   INFO(result.invalid.value_or("(valid)"));
   CHECK(!result.invalid);
   CHECK(result.failed == 0);
   CHECK(result.instances == 1);
   REQUIRE(result.samples.size() == 34);
   CHECK(result.gasUsed > 34ull * (8 << 20));
   REQUIRE(result.revision);
   auto rowKey = keyOf(service);
   rowKey.push_back('k');
   rowKey.push_back('1');
   auto row = bench.row(result.revision, 3, rowKey);
   REQUIRE(row);
   CHECK(row->size() == 8 << 20);
   CHECK(result.log.size() == 34);
}

TEST_CASE("Erased rows of the table of failed events are removed by blocks",
          "[index-events][removals]")
{
   REQUIRE(registered);
   const auto lines = readVectors();
   Bench      bench;
   auto       state = bench.state(moduleOf(lines, "fails-trap-unreachable"));
   // 200 events fail in one block
   {
      auto                      block = blockOn(state);
      std::vector<IndexRequest> requests;
      for (std::uint32_t i = 0; i < 200; ++i)
         requests.push_back(request(i));
      auto result = bench.partition.runRequests(3, block, requests);
      REQUIRE(!result.invalid);
      REQUIRE(result.failed == 200);
      REQUIRE(result.revision);
      state = result.revision;
   }
   REQUIRE(bench.failedRows(state, 3).size() == 200);
   auto at = [&](BlockNum number, BlockTime time, std::vector<IndexRequest> requests)
   {
      IndexBlock block;
      block.blockNum = number;
      block.time     = time;
      block.base     = state;
      return bench.partition.runRequests(3, block, requests);
   };
   auto erased = [&](BlockTime time)
   {
      Database db{bench.database, state};
      auto     session = db.startRead();
      return hasErasedIndexEvents(db, 3, time);
   };
   // An hour later, to the second, none is erased: the block has no
   // work for the thread, and a block without events stores nothing
   {
      const auto time = blockTimeFrom(blockTime + 60 * minute);
      CHECK(!erased(time));
      auto result = at(8, time, {});
      CHECK(!result.invalid);
      CHECK(!result.revision);
      CHECK(result.log.empty());
   }
   // One second more (the least a block's time can be later by) and all
   // are; a block removes 64, the first in key order
   {
      const auto time = blockTimeFrom(blockTime + 60 * minute + Seconds{1});
      CHECK(erased(time));
      // (not those of another thread's database)
      {
         Database db{bench.database, state};
         auto     session = db.startRead();
         CHECK(!hasErasedIndexEvents(db, 2, time));
      }
      auto result = at(8, time, {});
      INFO(result.invalid.value_or("(valid)"));
      REQUIRE(!result.invalid);
      REQUIRE(result.revision);
      auto rows = bench.failedRows(result.revision, 3);
      REQUIRE(rows.size() == 136);
      CHECK(rows.front().eventNum == 64);
      // The removals are writes of the block: in its log
      REQUIRE(result.log.size() == 64);
      CHECK(result.log.front() ==
            std::pair{DbId::events3, keyOf(failedIndexEventKey(blockNum, 0))});
      CHECK(result.log.back() ==
            std::pair{DbId::events3, keyOf(failedIndexEventKey(blockNum, 63))});
      state = result.revision;
   }
   // A block that fails an event of its own adds a row and removes two
   // more: 66
   {
      const auto time   = blockTimeFrom(blockTime + 61 * minute);
      auto       result = at(9, time, {request(0)});
      REQUIRE(!result.invalid);
      REQUIRE(result.failed == 1);
      REQUIRE(result.revision);
      auto rows = bench.failedRows(result.revision, 3);
      REQUIRE(rows.size() == 71);
      CHECK(rows.front().blockNum == blockNum);
      CHECK(rows.front().eventNum == 130);
      CHECK(rows.back().blockNum == 9);
      CHECK(rows.back().blockTime == time);
      CHECK(result.log.size() == 67);
      state = result.revision;
   }
   // 64 more
   {
      auto result = at(10, blockTimeFrom(blockTime + 62 * minute), {});
      REQUIRE(!result.invalid);
      REQUIRE(result.revision);
      CHECK(bench.failedRows(result.revision, 3).size() == 7);
      state = result.revision;
   }
   // The last six. The row of block 9 is not erased and stays
   {
      const auto time = blockTimeFrom(blockTime + 63 * minute);
      CHECK(erased(time));
      auto result = at(11, time, {});
      REQUIRE(!result.invalid);
      REQUIRE(result.revision);
      auto rows = bench.failedRows(result.revision, 3);
      REQUIRE(rows.size() == 1);
      CHECK(rows[0].blockNum == 9);
      CHECK(result.log.size() == 6);
      state = result.revision;
      CHECK(!erased(time));
      CHECK(!at(12, time, {}).revision);
   }
}

TEST_CASE("The end of the block and the root", "[index-events][root]")
{
   REQUIRE(registered);
   const auto lines = readVectors();
   Bench      bench;
   auto       code = psizam::read_wasm(PSIBASE_PSIZAM_INDEX_ROOT_SERVICE_WASM);
   const auto root = bench.state(hexOf(code));
   auto       rootOf = [](char byte)
   {
      Checksum256 result;
      result.fill(static_cast<std::uint8_t>(byte));
      return result;
   };
   auto run = [&](const ConstRevisionPtr& state, std::uint32_t thread, bool named,
                  std::uint32_t events)
   {
      auto block = blockOn(state);
      if (named)
         block.rootService = service;
      std::vector<IndexRequest> requests;
      for (std::uint32_t i = 0; i < events; ++i)
         requests.push_back(request(i, 0));
      auto result = bench.partition.runRequests(thread, block, requests);
      INFO(result.invalid.value_or("(valid)"));
      CHECK(!result.invalid);
      CHECK(result.events == events);
      for (std::uint32_t i = 0; i < events; ++i)
         CHECK(!block.failed.test(i));
      return result;
   };
   // (the fixture: from the second call of an instance on it reports 32
   // bytes of the number of the call; the third call fails after it has)
   //
   // A block without an event: the root service's instance is made for
   // the end of the block. The first call reports nothing
   {
      auto result = run(root, 1, true, 0);
      CHECK(result.instances == 1);
      CHECK(!result.root);
      CHECK(result.failed == 0);
      // (it ended, so the block has a revision of the thread's database)
      CHECK(result.revision);
   }
   // One event, then the end of the block in the same instance: its
   // second call
   {
      auto result = run(root, 1, true, 1);
      CHECK(result.instances == 1);
      CHECK(result.root == rootOf(2));
   }
   // Two events, and the end of the block is the third call: it reports
   // and fails. The root is the one from before it, and it is no event
   // that failed
   {
      auto result = run(root, 1, true, 2);
      CHECK(result.instances == 1);
      CHECK(result.root == rootOf(2));
      CHECK(result.failed == 0);
      CHECK(result.samples.size() == 2);
   }
   // Three events: the third reports and fails, and its root is taken
   // back. The end of the block is the first call of a new instance
   {
      auto result = run(root, 1, true, 3);
      CHECK(result.instances == 2);
      CHECK(result.root == rootOf(2));
      CHECK(result.failed == 1);
   }
   // A chain that names no root service: no call at the end of the block,
   // and what the service reports is not kept
   {
      auto result = run(root, 1, false, 2);
      CHECK(result.instances == 1);
      CHECK(!result.root);
   }
   // The end of the block is thread 1's: on another thread the service is
   // not called for it, and a root reported there fails the event
   {
      auto block        = blockOn(root);
      block.rootService = service;
      auto result       = bench.partition.runRequests(3, block, std::vector<IndexRequest>{});
      CHECK(!result.invalid);
      CHECK(result.instances == 0);
      CHECK(!result.root);
      CHECK(!result.revision);
   }
   {
      auto block        = blockOn(root);
      block.rootService = service;
      auto result = bench.partition.runRequests(3, block, std::vector{request(0), request(1)});
      CHECK(!result.invalid);
      // (the first call reports nothing and ends; the second reports)
      CHECK(result.failed == 1);
      CHECK(!block.failed.test(0));
      CHECK(block.failed.test(1));
      CHECK(!result.root);
   }
   // A root service that fails at the end of every block
   {
      const auto trapping = bench.state(moduleOf(lines, "thread-1-fails-trap"));
      auto       result   = run(trapping, 1, true, 0);
      CHECK(result.instances == 1);
      CHECK(!result.root);
      CHECK(!result.revision);
   }
}

// The vectors hold a call of db's open, of another service and of the
// service itself to "fails". Here the fixture makes a call and may go on
// after it: the arguments are an open's, and good ones, for whatever
// service and action is named.
namespace
{
   const AccountNumber dbService{"db"};
   const MethodNumber  openMethod{"open"};

   // db's open of the caller's rows under `prefix`, to read and write, as
   // the fixture reads a call from an event's value: the sender, the
   // service and the method, then the arguments as a service's wrapper
   // packs them; or the same arguments for another service or another
   // action
   std::vector<char> openCall(std::vector<char> prefix,
                              AccountNumber     to     = dbService,
                              MethodNumber      method = openMethod)
   {
      std::vector<char> result;
      for (std::uint64_t word : {service.value, to.value, method.value})
      {
         char bytes[sizeof(word)];
         std::memcpy(bytes, &word, sizeof(word));
         result.insert(result.end(), bytes, bytes + sizeof(word));
      }
      const auto arguments = psio::to_pssz(
          std::tuple{static_cast<std::uint32_t>(DbId::service), std::move(prefix), std::uint8_t{3}});
      result.insert(result.end(), arguments.begin(), arguments.end());
      return result;
   }

   // An event for the fixture that makes the call its value holds: `how`
   // is 'o' (the call and nothing else), 'i' (it asks for the handles of a
   // call, and writes through handle 0) or 'b' (both)
   IndexRequest calling(std::uint32_t number, char how, std::vector<char> call)
   {
      auto asked  = request(number);
      asked.key   = {how};
      asked.value = std::move(call);
      return asked;
   }
}  // namespace

TEST_CASE("Every call an index service makes is refused, whatever it names", "[index-events][call]")
{
   REQUIRE(registered);
   Bench      bench;
   auto       code  = psizam::read_wasm(PSIBASE_PSIZAM_INDEX_CALL_SERVICE_WASM);
   const auto state = bench.state(hexOf(code));
   const auto own   = keyOf(service);
   // Whether the event that makes the call, and does nothing else, fails
   auto fails = [&](std::vector<char> made)
   {
      auto block  = blockOn(state);
      auto asked  = calling(0, 'o', std::move(made));
      auto result = bench.partition.runRequests(3, block, std::span{&asked, 1});
      INFO(result.invalid.value_or("(valid)"));
      REQUIRE(!result.invalid);
      REQUIRE(result.samples.size() == 1);
      CHECK(block.failed.test(0) == result.samples[0].failed);
      return result.samples[0].failed;
   };
   // db's open of the service's own rows, which a service's library made
   // for its tables before every service started with handle 0
   CHECK(fails(openCall(own)));
   // Another service that has an action of that name, and itself
   CHECK(fails(openCall(own, AccountNumber{"idxa"})));
   CHECK(fails(openCall(own, service)));
   // Another action of db
   CHECK(fails(openCall(own, dbService, MethodNumber{"close"})));
   CHECK(fails(openCall(own, dbService, MethodNumber{"index"})));
}

// The service has its rows without a call: handle 0 is there when an event
// begins, in every instance of the block, and no call gives it another.
TEST_CASE("An index service writes through the handle it starts with, and a call gives it none",
          "[index-events][call]")
{
   REQUIRE(registered);
   Bench      bench;
   auto       code   = psizam::read_wasm(PSIBASE_PSIZAM_INDEX_CALL_SERVICE_WASM);
   const auto state  = bench.state(hexOf(code));
   const auto own    = keyOf(service);
   auto       rowKey = own;
   rowKey.push_back('k');
   rowKey.push_back('1');
   const std::vector<char> hello{'h', 'e', 'l', 'l', 'o'};
   // One event that makes no call: it asks for the handles of a call (there
   // are none) and writes through handle 0
   {
      auto block = blockOn(state);
      auto result =
          bench.partition.runRequests(3, block, std::vector{calling(0, 'i', openCall(own))});
      INFO(result.invalid.value_or("(valid)"));
      REQUIRE(!result.invalid);
      REQUIRE(result.samples.size() == 1);
      CHECK(!result.samples[0].failed);
      CHECK(!block.failed.test(0));
      REQUIRE(result.revision);
      CHECK(bench.row(result.revision, 3, rowKey) == hello);
      CHECK(result.log == Database::WriteLog{{DbId::events3, rowKey}});
   }
   // One event that calls and then writes: it fails at the call, and
   // nothing of it is in the database but the row of its failure
   {
      auto block = blockOn(state);
      auto result =
          bench.partition.runRequests(3, block, std::vector{calling(0, 'b', openCall(own))});
      INFO(result.invalid.value_or("(valid)"));
      REQUIRE(!result.invalid);
      REQUIRE(result.samples.size() == 1);
      CHECK(result.samples[0].failed);
      CHECK(block.failed.test(0));
      REQUIRE(result.revision);
      CHECK(!bench.row(result.revision, 3, rowKey));
      CHECK(bench.failedRows(result.revision, 3).size() == 1);
      CHECK(result.log ==
            Database::WriteLog{{DbId::events3, keyOf(failedIndexEventKey(blockNum, 0))}});
   }
   // One event calls and fails, and its instance is dropped; the next, in
   // an instance of its own, writes through handle 0 and ends
   {
      auto block  = blockOn(state);
      auto result = bench.partition.runRequests(
          3, block, std::vector{calling(0, 'o', openCall(own)), calling(1, 'i', openCall(own))});
      INFO(result.invalid.value_or("(valid)"));
      REQUIRE(!result.invalid);
      REQUIRE(result.samples.size() == 2);
      CHECK(result.samples[0].failed);
      CHECK(!result.samples[1].failed);
      CHECK(result.instances == 2);
      CHECK(block.failed.test(0));
      CHECK(!block.failed.test(1));
      REQUIRE(result.revision);
      CHECK(bench.row(result.revision, 3, rowKey) == hello);
   }
}
