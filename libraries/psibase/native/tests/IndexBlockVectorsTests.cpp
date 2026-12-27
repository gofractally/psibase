// Whole blocks with index requests: the join (BlockContext::writeRevision),
// held to the chain of five blocks the Rust node recorded for a second
// implementation (rust/node/psinode-native/tests/data/index-block-vectors.txt;
// the Rust test recorded_blocks_vectors, tests/index_threads.rs). The file's
// head says what its lines are. Here its blocks are produced again from
// their transactions and must be the file's bytes, and the file's bytes
// are applied to a node that never saw the producer, which must then hold
// what the file says: the header, the record of failed events, every row
// of the three events databases, and the state checksum. Then what a node
// that follows refuses of a block's record.

#include <catch2/catch_all.hpp>

#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/ForkDb.hpp>
#include <psibase/IndexThreads.hpp>
#include <psibase/Socket.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/stateDelta.hpp>
#include <psio/pssz.hpp>
#include <psio/key.hpp>

#include <algorithm>
#include <array>
#include <chrono>
#include <cstdint>
#include <fstream>
#include <functional>
#include <map>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <utility>
#include <vector>

#include "IndexBlockChain.hpp"
#include "TempDirectory.hpp"

using namespace psibase;

// KNOWN TO FAIL, gofractally/psibase#3374 and #3275: the node program written in C++ makes no
// deployment root, has no native table 31 and gives proofs 512 pages where the recorded blocks
// have 8 (doc/consensus/cpp-follows.md), so it does not come to the recorded blocks.
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("The blocks the Rust node recorded are produced here byte for byte",
          "[index-blocks][vectors][!shouldfail]")
{
   REQUIRE(registered);
   const auto recorded = readVectors();
   const auto blocks   = blocksOf(recorded);
   REQUIRE(blocks.size() == 5);
   Node node;
   for (const auto& block : blocks)
   {
      INFO("block " << block.header.blockNum);
      // (the genesis block takes the time a first block has)
      auto [produced, id] = node.produce(
          block.header.blockNum == 2 ? std::nullopt : std::optional{block.header.time},
          block.transactions);
      CHECK(node.lines(produced, id) == linesOf(recorded, block.header.blockNum));
   }
}

// KNOWN TO FAIL, gofractally/psibase#3374 and #3275: the node program written in C++ makes no
// deployment root, has no native table 31 and gives proofs 512 pages where the recorded blocks
// have 8 (doc/consensus/cpp-follows.md), so it does not come to the recorded blocks.
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("A node that applies the recorded blocks holds what the file says",
          "[index-blocks][vectors][!shouldfail]")
{
   REQUIRE(registered);
   const auto recorded = readVectors();
   const auto blocks   = blocksOf(recorded);
   REQUIRE(blocks.size() == 5);
   // What the chain is meant to show is in the file
   auto recordLine = [&](BlockNum num) { return linesOf(recorded, num).at(2); };
   CHECK(recordLine(2) == "record\t2\tnone\t-");
   CHECK(recordLine(3) == "record\t3\t12\t2,6,10");
   CHECK(recordLine(4) == "record\t4\t8\t2,6");
   CHECK(recordLine(5) == "record\t5\tnone\t-");
   CHECK(recordLine(6) == "record\t6\t4\t2");
   // (twice: with index contexts made here, and with the ones psinode
   // makes)
   for (bool asPsinode : {false, true})
   {
   INFO((asPsinode ? "index contexts of SharedState" : "index contexts of the test"));
   Node        node{asPsinode};
   std::size_t lines = 0;
   for (const auto& block : blocks)
   {
      INFO("block " << block.header.blockNum);
      const auto id       = node.apply(block);
      const auto ours     = node.lines(block, id);
      const auto expected = linesOf(recorded, block.header.blockNum);
      REQUIRE(ours.size() == expected.size());
      for (std::size_t i = 0; i < ours.size(); ++i)
      {
         INFO("line " << i);
         CHECK(ours[i] == expected[i]);
      }
      lines += ours.size();
   }
   CHECK(lines == recorded.size());
   }
}

TEST_CASE("The contexts psinode makes for index work", "[index-blocks][contexts]")
{
   REQUIRE(registered);
   Node node{true};
   auto metered = node.shared->makeIndexContext(WasmCache::metered(16, nullptr));
   auto plain   = node.shared->makeIndexContext(node.cache);
   REQUIRE(metered);
   REQUIRE(plain);
   CHECK(metered->wasmCache.isMetered());
   CHECK(!plain->wasmCache.isMetered());
   // (no traces: nothing reads an index event's)
   CHECK(!metered->trace);
   CHECK(!plain->trace);
   // Not the contexts the node hands out for everything else
   auto other = node.shared->getSystemContext();
   CHECK(other.get() != metered.get());
   CHECK(other.get() != plain.get());
   CHECK(!other->indexPartition);
   // and what the node is told about those is not about these
   node.shared->setTrace(false);
   CHECK(!other->trace);
   node.shared->setTrace(true);
   CHECK(other->trace);
   CHECK(!metered->trace);
   CHECK(!plain->trace);
   // An index context is its owner's to destroy: the shared state goes on
   // without it (it walks the contexts it knows for setTrace and for the
   // memory statistics)
   metered.reset();
   plain.reset();
   node.shared->setTrace(false);
   CHECK(!other->trace);
   (void)node.shared->linearMemorySpan();
}

// The index work is done for a block of the chain. A block that is run
// without being one (nothing in a node does that with a context that has
// an index partition; the Rust node's keep_ui_events) is held to the
// count of its record and no more, and nothing is indexed.
//
// KNOWN TO FAIL, gofractally/psibase#3374 and #3275: the node program written in C++ makes no
// deployment root, has no native table 31 and gives proofs 512 pages where the recorded blocks
// have 8 (doc/consensus/cpp-follows.md), so it does not come to the recorded blocks.
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("A block that is not the chain's is not indexed", "[index-blocks][record][!shouldfail]")
{
   REQUIRE(registered);
   const auto recorded = readVectors();
   const auto blocks   = blocksOf(recorded);
   REQUIRE(blocks.size() == 5);
   Node node;
   node.apply(blocks[0]);
   node.apply(blocks[1], false);
   for (const auto& rows : node.events())
      CHECK(rows.empty());
   // (the same block as the chain's: the control)
   Node chain;
   chain.apply(blocks[0]);
   chain.apply(blocks[1]);
   CHECK(!chain.events()[2].empty());
}

// A block removes erased rows of the tables of failed events, so a thread
// whose table has one works in a block that has no request for it. After
// the recorded block 4 the database of thread 3 holds five rows of failed
// events; a block with no transaction, 61 minutes later, removes them
// (thread 3 has no request and no end of the block to run). A node that
// follows comes to the same block.
//
// KNOWN TO FAIL, gofractally/psibase#3374 and #3275: the node program written in C++ makes no
// deployment root, has no native table 31 and gives proofs 512 pages where the recorded blocks
// have 8 (doc/consensus/cpp-follows.md), so it does not come to the recorded blocks.
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("A block without an index request removes the erased rows of failed events",
          "[index-blocks][removals][!shouldfail]")
{
   REQUIRE(registered);
   const auto recorded = readVectors();
   const auto blocks   = blocksOf(recorded);
   REQUIRE(blocks.size() == 5);
   const auto table = psio::to_key(failedIndexEventPrefix());
   auto       failedRows = [&](Node& node)
   {
      std::size_t count = 0;
      for (const auto& [key, value] : node.rows(DbId::events3))
         count += key.size() >= table.size() &&
                  std::equal(table.begin(), table.end(), key.begin());
      return count;
   };
   Node producer, follower;
   for (std::size_t i = 0; i < 3; ++i)
   {
      producer.apply(blocks[i]);
      follower.apply(blocks[i]);
   }
   CHECK(failedRows(producer) == 5);
   const auto later = blockTimeFrom(blocks[2].header.time + std::chrono::minutes{61});
   auto [made, id]  = producer.produce(later, {});
   CHECK(made.transactions.empty());
   CHECK(!made.failedEvents);
   CHECK(failedRows(producer) == 0);
   CHECK(follower.apply(made) == id);
   CHECK(failedRows(follower) == 0);
   CHECK(follower.events() == producer.events());
   CHECK(psio::to_pssz(follower.checksum()) == psio::to_pssz(producer.checksum()));
}

// The tree an index thread built for its events database becomes the
// block's whole (Database::adoptEvents): the chain's thread writes nothing
// to such a database, so there is nothing to put on top.
TEST_CASE("An events database is taken whole from the revision that built it",
          "[index-blocks][adopt]")
{
   TempDirectory    directory;
   SharedDatabase   database{directory.path / "db",
                             {64ull << 20, 64ull << 20, 64ull << 20, 64ull << 20}};
   WriterPtr        writer = database.createWriter();
   ConstRevisionPtr empty  = database.getHead();
   const std::vector<char> key{'k'}, value{'v'}, other{'o'};
   auto get = [](Database& db, DbId id, const std::vector<char>& key)
   {
      std::optional<std::vector<char>> result;
      if (auto found = db.kvGetRaw(id, key))
         result.emplace(found->begin(), found->end());
      return result;
   };
   // What a thread built: a row in events2, and one in service that is
   // not its to give
   ConstRevisionPtr built;
   {
      Database db{database, empty};
      auto     session = db.startWrite(writer);
      db.kvPutRaw(DbId::events2, key, value);
      db.kvPutRaw(DbId::service, key, value);
      built = db.getModifiedRevision();
   }
   {
      Database db{database, empty};
      auto     session = db.startWrite(writer);
      db.kvPutRaw(DbId::service, other, value);
      db.adoptEvents(2, built);
      CHECK(get(db, DbId::events2, key) == value);
      // That database and no other; what the session wrote stays
      CHECK(!get(db, DbId::events3, key));
      CHECK(!get(db, DbId::events1, key));
      CHECK(!get(db, DbId::service, key));
      CHECK(get(db, DbId::service, other) == value);
      // and it is in the revision the session makes
      auto     after = db.getModifiedRevision();
      Database read{database, after};
      auto     reading = read.startRead();
      CHECK(get(read, DbId::events2, key) == value);
      CHECK(get(read, DbId::service, other) == value);
      CHECK(!get(read, DbId::service, key));
      // The threads of index requests are 1 to 3
      CHECK_THROWS_WITH(db.adoptEvents(0, built), "no such events database");
      CHECK_THROWS_WITH(db.adoptEvents(4, built), "no such events database");
      // Not inside a nested session
      {
         auto nested = db.startWrite(writer);
         CHECK_THROWS_WITH(db.adoptEvents(3, built),
                           "adoptEvents needs the top-level write session");
      }
   }
   // A session that wrote the database itself has no tree to take
   {
      Database db{database, empty};
      auto     session = db.startWrite(writer);
      db.kvPutRaw(DbId::events2, other, value);
      CHECK_THROWS_WITH(db.adoptEvents(2, built), "an events database has one writer");
      db.adoptEvents(3, built);
   }
   // Nor one that only reads
   {
      Database db{database, empty};
      auto     session = db.startRead();
      CHECK_THROWS_WITH(db.adoptEvents(2, built),
                        "adoptEvents needs the top-level write session");
   }
}

// KNOWN TO FAIL, gofractally/psibase#3374 and #3275: the node program written in C++ makes no
// deployment root, has no native table 31 and gives proofs 512 pages where the recorded blocks
// have 8 (doc/consensus/cpp-follows.md), so it does not come to the recorded blocks.
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("A node that follows holds a block to its record of failed events at the join",
          "[index-blocks][record][!shouldfail]")
{
   REQUIRE(registered);
   const auto recorded = readVectors();
   const auto blocks   = blocksOf(recorded);
   REQUIRE(blocks.size() == 5);
   // Blocks 3 (12 index requests, of which 2, 6 and 10 fail) and 5 (no
   // index request) with another record, on a node that has the blocks
   // before. What refuses each; then the block as it was recorded is
   // applied and the node holds what the file says: nothing of a block
   // that was refused is left.
   struct Case
   {
      BlockNum                         num;
      std::optional<std::vector<char>> record;
      std::string                      refusal;
   };
   const std::vector<Case> cases{
       // An event that fails here and is not marked
       {3, recordWith(12, {2, 6}),
        "event 10 of the block is not in its record of failed events and failed in index service "
        "idxfail here: "},
       {3, std::nullopt,
        "event 2 of the block is not in its record of failed events and failed in index service "
        "idxfail here: "},
       // An event that is marked and is indexed here
       {3, recordWith(12, {0, 2, 6, 10}),
        "the block's record of failed events marks event 0 and index service idxa indexed it here"},
       // A service that cannot fail, marked
       {3, recordWith(12, {2, 3, 6, 10}),
        "the block's record of failed events marks event 3 of idxtree, which cannot fail"},
       // The count is not the number of the block's index requests
       {3, recordWith(13, {2, 6, 10}),
        "the block's record of failed events does not match its index requests"},
       {3, recordWith(11, {2, 6, 10}),
        "the block's record of failed events does not match its index requests"},
       {5, recordWith(1, {0}),
        "the block's record of failed events does not match its index requests"},
       // Bytes that are no record
       {3, std::vector<char>{7}, "the block's record of failed events is not valid"},
       {3, std::vector<char>{}, "the block's record of failed events is not valid"},
   };
   for (const auto& c : cases)
   {
      INFO("block " << c.num << ", refused with: " << c.refusal);
      Node node;
      for (const auto& block : blocks)
      {
         if (block.header.blockNum < c.num)
         {
            node.apply(block);
            continue;
         }
         auto changed         = block;
         changed.failedEvents = c.record;
         const auto before    = node.revision;
         const auto refusal   = node.refuses(std::move(changed));
         REQUIRE(refusal.has_value());
         INFO(*refusal);
         CHECK(refusal->starts_with(c.refusal));
         CHECK(node.revision == before);
         const auto id = node.apply(block);
         CHECK(node.lines(block, id) == linesOf(recorded, block.header.blockNum));
         break;
      }
   }
}

// The events databases are state like any other: what the index work of a
// block wrote is in the block's state delta (doc/consensus/state-deltas.md,
// section 14: delta databases 3, 4 and 5), having entered the block's
// write log at the join. The transactions of the recorded chain, produced
// again by a node that makes a delta of every block; a second node is
// built from the deltas alone and runs no service.
TEST_CASE("What a block's index events wrote is in the block's state delta",
          "[index-blocks][delta]")
{
   REQUIRE(registered);
   const auto recorded = readVectors();
   const auto blocks   = blocksOf(recorded);
   REQUIRE(blocks.size() == 5);
   Node producer;
   producer.makesDeltas = true;
   Node        built;
   // Records of the three databases the deltas held: rows put, rows
   // removed, rows changed in part
   std::size_t puts = 0, removals = 0, parts = 0;
   for (const auto& block : blocks)
   {
      const auto num = block.header.blockNum;
      INFO("block " << num);
      const auto before = producer.events();
      const auto named  = producer.lastDelta;
      auto [produced, id] = producer.produce(
          num == 2 ? std::nullopt : std::optional{block.header.time}, block.transactions);
      // The header names the delta of the block before, so it is not the
      // recorded block; what the block left in the three databases is
      CHECK(produced.header.previousDelta == named);
      const auto after = producer.events();
      {
         const auto               ours     = producer.lines(produced, id);
         const auto               expected = linesOf(recorded, num);
         std::vector<std::string> ourRows, theirRows;
         for (const auto& line : ours)
            if (line.starts_with("row\t"))
               ourRows.push_back(line);
         for (const auto& line : expected)
            if (line.starts_with("row\t"))
               theirRows.push_back(line);
         CHECK(ourRows == theirRows);
      }

      // The delta: of each of the three databases it holds a record of
      // every row the block changed, and of no other row; and none of the
      // history index, which is each node's own
      const auto&                             delta = producer.lastDeltaBytes;
      std::array<std::map<std::vector<char>, state_delta::Kind>, 3> held;
      {
         state_delta::Reader reader{delta};
         CHECK(reader.first() == num);
         CHECK(reader.last() == num);
         while (auto record = reader.next())
         {
            CHECK(record->database != state_delta::dbEvents0);
            if (record->database < state_delta::dbEvents1)
               continue;
            std::vector<char> key(record->key.begin(), record->key.end());
            held[record->database - state_delta::dbEvents1][key] = record->kind;
         }
      }
      for (std::size_t i = 0; i < 3; ++i)
      {
         INFO("events" << i + 1);
         std::size_t changed = 0;
         for (const auto& [key, value] : after[i])
         {
            auto was = before[i].find(key);
            if (was != before[i].end() && was->second == value)
            {
               CHECK(!held[i].contains(key));
               continue;
            }
            ++changed;
            REQUIRE(held[i].contains(key));
            if (was == before[i].end())
            {
               CHECK(held[i][key] == state_delta::Kind::put);
               ++puts;
            }
            else
            {
               CHECK(held[i][key] != state_delta::Kind::remove);
               parts += held[i][key] == state_delta::Kind::part;
            }
         }
         for (const auto& [key, value] : before[i])
            if (!after[i].contains(key))
            {
               ++changed;
               REQUIRE(held[i].contains(key));
               CHECK(held[i][key] == state_delta::Kind::remove);
               ++removals;
            }
         CHECK(held[i].size() == changed);
      }

      // The node built from the deltas: the same three databases and the
      // same state checksum, the roots of the three in it
      {
         Database db{built.database, built.revision};
         auto     session = db.startWrite(built.writer);
         state_delta::apply(db, delta);
         built.revision = db.getModifiedRevision();
      }
      CHECK(built.events() == after);
      CHECK(psio::to_pssz(built.checksum()) == psio::to_pssz(producer.checksum()));
      if (num >= 3)
         CHECK(producer.checksum().eventsRoots.has_value());
   }
   // (rows of events that were indexed and of events that failed; the five
   // rows of failed events block 6 removes; rows written again)
   CHECK(puts >= 10);
   CHECK(removals == 5);
   CHECK(parts + puts > removals);
}
