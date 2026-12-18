// A test chain indexes: the index requests of its blocks are run when a
// block is finished, by the node's own code (BlockContext::writeRevision,
// the join), as on a node; a block a test pushes by its stored row is
// indexed too; a test reads the events databases of index threads 1 to 3
// by their numbers (17, 18, 19) and writes none of them; and a row of the
// index settings a test writes between blocks holds from the next block.
// (The Rust node's INDEX-THREADS.md, "The tester".)
//
// The chain is the one the Rust node recorded for a second implementation
// (rust/node/psinode-native/tests/data/index-block-vectors.txt): its
// transactions are given to a test chain by a module, in a psitest process
// ($PSITEST_EXECUTABLE), and what the module reads back, and what the
// chain's directory holds afterwards, is held to the file and to a node
// that made the same blocks with the node's library in this process.
//
// The twin of rust/node/psitest/tests/index.rs, with the services the
// recorded chain has.

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include <psibase/blockStore.hpp>
#include <psibase/indexRequests.hpp>
#include <psibase/trace.hpp>

#include <sys/wait.h>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <optional>
#include <sstream>

#include "IndexBlockChain.hpp"

using namespace psibase;

namespace
{
   const storage::database_config sizes{1ull << 27, 1ull << 27, 1ull << 27, 1ull << 27};

   // Where a module keeps the key a walk goes on from, and what a call
   // gave; its data is below both
   constexpr std::size_t keyAt    = 1u << 20;
   constexpr std::size_t resultAt = (1u << 20) + 65536;
   constexpr std::size_t pages    = 48;

   std::string dataOf(std::span<const char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       result;
      for (unsigned char b : bytes)
      {
         result += '\\';
         result += digits[b >> 4];
         result += digits[b & 15];
      }
      return result;
   }

   std::string number(DbId db)
   {
      return "(i32.const " + std::to_string(static_cast<std::uint32_t>(db)) + ")";
   }

   // A module: the calls of a test, in the order made. What a call gave is
   // written to the module's standard output: four bytes of its size (-1:
   // nothing), then its bytes. A range call's row is its value, then its
   // key. A host function that refuses a call ends the module, and the
   // process says why.
   struct Module
   {
      std::string data;
      std::string body;
      std::size_t at = 4096;

      std::size_t place(std::span<const char> bytes)
      {
         const auto here = at;
         if (!bytes.empty())
            data += "  (data (i32.const " + std::to_string(here) + ") \"" + dataOf(bytes) + "\")\n";
         at += bytes.size() + 8;
         REQUIRE(at < keyAt);
         return here;
      }
      std::string span(std::span<const char> bytes)
      {
         return "(i32.const " + std::to_string(place(bytes)) + ") (i32.const " +
                std::to_string(bytes.size()) + ")";
      }

      // A temporary chain
      void create()
      {
         body += "    (local.set $c (call $create (i64.const 134217728) (i64.const 134217728) "
                 "(i64.const 134217728) (i64.const 134217728)))\n";
      }
      // A new chain in a directory
      void open(const std::filesystem::path& directory)
      {
         const auto  path = directory.string();
         std::string four;
         for (int i = 0; i < 4; ++i)
            four += std::string{0, 0, 0, 8, 0, 0, 0, 0};
         at                = (at + 7) & ~std::size_t{7};
         const auto config = place(four);
         // (oflags: create and exclusive; rights: read and write)
         body += "    (local.set $c (call $open " + span(path) +
                 " (i32.const 5) (i64.const 66) (i32.const " + std::to_string(config) + ")))\n";
      }
      // (no producer, term 0, nothing committed: as the recorded chain)
      void start(BlockTime time)
      {
         // (the tester's startBlock takes a block's time as it is: seconds
         // in 32 unsigned bits)
         body += "    (call $start (local.get $c) (i32.const " + std::to_string(secondsOf(time)) +
                 ") (i64.const 0) (i32.const 0) (i32.const 0))\n";
      }
      void finish() { body += "    (call $finish (local.get $c))\n"; }
      // Gives the transaction's trace
      void push(const psio::shared_pssz<Transaction>& transaction)
      {
         SignedTransaction signedTransaction;
         signedTransaction.transaction = transaction;
         body += "    (call $show (call $pushTrx (local.get $c) " +
                 span(psio::to_pssz(signedTransaction)) + "))\n";
      }
      // Gives the block's id
      void pushStored(std::span<const char> row)
      {
         body += "    (call $show (call $pushStored (local.get $c) " + span(row) + "))\n";
      }
      void get(DbId db, std::span<const char> key)
      {
         body += "    (call $show (call $get (local.get $c) " + number(db) + " " + span(key) + "))\n";
      }
      void greaterEqual(DbId db, std::span<const char> key, std::uint32_t match)
      {
         body += "    (drop (call $showRow (call $ge (local.get $c) " + number(db) + " " +
                 span(key) + " (i32.const " + std::to_string(match) + "))))\n";
      }
      void lessThan(DbId db, std::span<const char> key, std::uint32_t match)
      {
         body += "    (drop (call $showRow (call $lt (local.get $c) " + number(db) + " " +
                 span(key) + " (i32.const " + std::to_string(match) + "))))\n";
      }
      void max(DbId db, std::span<const char> key)
      {
         body += "    (drop (call $showRow (call $max (local.get $c) " + number(db) + " " +
                 span(key) + ")))\n";
      }
      // Every row of a database, in key order, by kvGreaterEqual; then
      // nothing
      void all(DbId db) { body += "    (call $all (local.get $c) " + number(db) + ")\n"; }
      void events()
      {
         all(DbId::events1);
         all(DbId::events2);
         all(DbId::events3);
      }
      void put(DbId db, std::span<const char> key, std::span<const char> value)
      {
         body += "    (call $put (local.get $c) " + number(db) + " " + span(key) + " " +
                 span(value) + ")\n";
      }
      void remove(DbId db, std::span<const char> key)
      {
         body += "    (call $remove (local.get $c) " + number(db) + " " + span(key) + ")\n";
      }
      void commit() { body += "    (call $commit (local.get $c))\n"; }
      // The two calls of the loader of a snapshot file (testerApi.hpp)
      void putEvents(DbId db, std::span<const char> key, std::span<const char> value)
      {
         body += "    (call $putEvents (local.get $c) " + number(db) + " " + span(key) + " " +
                 span(value) + ")\n";
      }
      void clearEvents() { body += "    (call $clearEvents (local.get $c))\n"; }

      std::string text() const
      {
         const auto key    = std::to_string(keyAt);
         const auto result = std::to_string(resultAt);
         return R"((module
  (import "psibase" "createChain" (func $create (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "openChain" (func $open (param i32 i32 i32 i64 i32) (result i32)))
  (import "psibase" "pushStoredBlock" (func $pushStored (param i32 i32 i32) (result i32)))
  (import "psibase" "startBlock" (func $start (param i32 i32 i64 i32 i32)))
  (import "psibase" "finishBlock" (func $finish (param i32)))
  (import "psibase" "pushTransaction" (func $pushTrx (param i32 i32 i32) (result i32)))
  (import "psibase" "kvGet" (func $get (param i32 i32 i32 i32) (result i32)))
  (import "psibase" "kvGreaterEqual" (func $ge (param i32 i32 i32 i32 i32) (result i32)))
  (import "psibase" "kvLessThan" (func $lt (param i32 i32 i32 i32 i32) (result i32)))
  (import "psibase" "kvMax" (func $max (param i32 i32 i32 i32) (result i32)))
  (import "psibase" "kvPut" (func $put (param i32 i32 i32 i32 i32 i32)))
  (import "psibase" "kvRemove" (func $remove (param i32 i32 i32 i32)))
  (import "psibase" "commitState" (func $commit (param i32)))
  (import "psibase" "putEventsRow" (func $putEvents (param i32 i32 i32 i32 i32 i32)))
  (import "psibase" "clearEvents" (func $clearEvents (param i32)))
  (import "psibase" "getResult" (func $result (param i32 i32 i32) (result i32)))
  (import "psibase" "getKey" (func $key (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $fd_write (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") )" +
                std::to_string(pages) + R"()
)" + data + R"(  (func $write (param $ptr i32) (param $len i32)
    (i32.store (i32.const 16) (local.get $ptr))
    (i32.store (i32.const 20) (local.get $len))
    (if (call $fd_write (i32.const 1) (i32.const 16) (i32.const 1) (i32.const 24))
      (then (call $exit (i32.const 90)))))
  (func $size (param $n i32)
    (i32.store (i32.const 32) (local.get $n))
    (call $write (i32.const 32) (i32.const 4)))
  ;; what the last call gave: its size, then its bytes (-1: nothing)
  (func $show (param $n i32)
    (call $size (local.get $n))
    (if (i32.ne (local.get $n) (i32.const -1))
      (then
        (drop (call $result (i32.const )" +
                result + R"() (local.get $n) (i32.const 0)))
        (call $write (i32.const )" +
                result + R"() (local.get $n)))))
  ;; the row a range call gave: its value, then its key, which is left
  ;; where a walk goes on from. The key's size; -1 when there was no row
  (func $showRow (param $n i32) (result i32)
    (local $k i32)
    (call $show (local.get $n))
    (if (i32.eq (local.get $n) (i32.const -1))
      (then (return (i32.const -1))))
    (local.set $k (call $key (i32.const )" +
                key + R"() (i32.const 65000)))
    (call $size (local.get $k))
    (call $write (i32.const )" +
                key + R"() (local.get $k))
    (local.get $k))
  ;; every row of a database: from the empty key, then from each key with
  ;; a zero byte after it
  (func $all (param $c i32) (param $db i32)
    (local $k i32)
    (loop $next
      (local.set $k
        (call $showRow
          (call $ge (local.get $c) (local.get $db) (i32.const )" +
                key + R"() (local.get $k) (i32.const 0))))
      (if (i32.ne (local.get $k) (i32.const -1))
        (then
          (i32.store8 (i32.add (i32.const )" +
                key + R"() (local.get $k)) (i32.const 0))
          (local.set $k (i32.add (local.get $k) (i32.const 1)))
          (br $next)))))
  (func (export "_start") (local $c i32)
)" + body + R"(    (call $exit (i32.const 0))))
)";
      }
   };

   // What a module wrote, read in the order written
   struct Output
   {
      std::string bytes;
      std::size_t at = 0;

      using Item = std::optional<std::vector<char>>;
      Item next()
      {
         REQUIRE(at + 4 <= bytes.size());
         std::uint32_t size;
         std::memcpy(&size, bytes.data() + at, 4);
         at += 4;
         if (size == 0xffff'ffffu)
            return std::nullopt;
         REQUIRE(at + size <= bytes.size());
         std::vector<char> result(bytes.begin() + at, bytes.begin() + at + size);
         at += size;
         return result;
      }
      // A range call's row: its key and its value; none if it gave nothing
      std::optional<std::pair<std::vector<char>, std::vector<char>>> row()
      {
         auto value = next();
         if (!value)
            return std::nullopt;
         auto key = next();
         REQUIRE(key.has_value());
         return std::pair{std::move(*key), std::move(*value)};
      }
      // What Module::all wrote
      Node::Rows rows()
      {
         Node::Rows result;
         while (auto found = row())
         {
            // (in key order, each key once)
            REQUIRE((result.empty() || std::prev(result.end())->first < found->first));
            result.emplace(std::move(found->first), std::move(found->second));
         }
         return result;
      }
      std::array<Node::Rows, 3> events() { return {rows(), rows(), rows()}; }
      // The error of the trace a pushed transaction gave
      std::optional<std::string> error()
      {
         auto trace = next();
         REQUIRE(trace.has_value());
         return psio::from_pssz<TransactionTrace>(*trace).error;
      }
      bool done() const { return at == bytes.size(); }
   };

   struct Run
   {
      int         status;
      std::string said;
      Output      output;
   };
   // psitest on a module: how it ended, what it wrote to stderr, and what
   // the module wrote
   Run psitest(const std::filesystem::path& path, const Module& module)
   {
      const char* exe = std::getenv("PSITEST_EXECUTABLE");
      REQUIRE(exe != nullptr);
      std::ofstream{path, std::ios::binary} << module.text();
      const auto        out     = path.string() + ".stdout";
      const auto        err     = path.string() + ".stderr";
      const std::string command = "env -u PSITEST_TIMEOUT -u PSITEST_DEBUG_MODULE '" +
                                  std::string(exe) + "' '" + path.string() + "' < /dev/null > '" +
                                  out + "' 2> '" + err + "'";
      const int         result  = std::system(command.c_str());
      auto              read    = [](const std::string& name)
      {
         std::ifstream     in{name, std::ios::binary};
         std::stringstream text;
         text << in.rdbuf();
         return text.str();
      };
      return {WIFEXITED(result) ? WEXITSTATUS(result) : -1, read(err), Output{read(out)}};
   }

   // A directory no process has open, as this test reads it
   struct Stopped
   {
      SharedDatabase database;
      explicit Stopped(const std::filesystem::path& directory)
          : database{directory, sizes, storage::open_mode::read_only}
      {
      }
      Checksum256 head()
      {
         Database db{database, database.getHead()};
         auto     session = db.startRead();
         auto     status  = db.kvGet<StatusRow>(StatusRow::db, statusKey());
         REQUIRE(status.has_value());
         REQUIRE(status->head.has_value());
         return status->head->blockId;
      }
      // A block of the block log, and its id
      std::pair<Block, Checksum256> block(BlockNum num)
      {
         Database db{database, database.getHead()};
         auto     session = db.startRead();
         auto     row     = db.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
         REQUIRE(row.has_value());
         return {fromStored(*row), storedBlockId(*row)};
      }
      Node::Rows rows(DbId id)
      {
         Node::Rows        result;
         Database          db{database, database.getHead()};
         auto              session = db.startRead();
         std::vector<char> from;
         while (auto found = db.kvGreaterEqualRaw(id, from, 0))
         {
            from.assign(found->key.begin(), found->key.end());
            result[from].assign(found->value.begin(), found->value.end());
            from.push_back(0);
         }
         return result;
      }
      std::array<Node::Rows, 3> events()
      {
         return {rows(DbId::events1), rows(DbId::events2), rows(DbId::events3)};
      }
      snapshot::StateChecksum checksum()
      {
         return BuildStateChecksum{database.getHead(), database}();
      }
   };

   // The rows the file says the three events databases hold after a block
   std::array<Node::Rows, 3> recordedEvents(const std::vector<std::string>& lines, BlockNum num)
   {
      std::array<Node::Rows, 3> result;
      for (const auto& line : linesOf(lines, num))
      {
         auto f = fields(line);
         if (f[0] != "row")
            continue;
         REQUIRE(f.size() == 5);
         const auto db = std::stoul(f[2]);
         REQUIRE((db >= 17 && db <= 19));
         result[db - 17][unhex(f[3])] = unhex(f[4]);
      }
      return result;
   }

   // The time a recorded block is produced at (the genesis block: none)
   std::optional<BlockTime> timeOf(const Block& block)
   {
      return block.header.blockNum == 2 ? std::nullopt : std::optional{block.header.time};
   }
}  // namespace

// The recorded chain, built by a test: for each of its five blocks the
// module starts a block at the block's time, pushes the block's
// transactions and finishes it. A node in this process makes the same
// blocks with the node's library (with state deltas, as a test chain
// makes them: the headers differ from the file's in what names the delta
// of the block before, and in nothing else).
TEST_CASE("a block of a test chain is indexed")
{
   REQUIRE(registered);
   const auto recorded = readVectors();
   const auto blocks   = blocksOf(recorded);
   REQUIRE(blocks.size() == 5);
   TempDirectory dir;

   Node node;
   node.makesDeltas = true;
   std::vector<Checksum256> ids;
   Module                   module;
   module.open(dir.path / "chain");
   // The last row of thread 3's database after block 3: read by its key,
   // as the row before the end, and as the greatest
   const auto after3 = recordedEvents(recorded, 3);
   REQUIRE(!after3[2].empty());
   const std::pair<std::vector<char>, std::vector<char>> last = *std::prev(after3[2].end());
   std::vector<char> beyond(last.first.size() + 1, '\xff');
   for (const auto& block : blocks)
   {
      const auto num = block.header.blockNum;
      auto [made, id] = node.produce(timeOf(block), block.transactions);
      ids.push_back(id);
      module.start(block.header.time);
      for (const auto& transaction : block.transactions)
         module.push(transaction);
      // A read while a block is built is of the block before
      if (num == 4)
         module.events();
      module.finish();
      // A read between blocks is of the head
      module.events();
      if (num == 3)
      {
         module.get(DbId::events3, last.first);
         module.get(DbId::events2, last.first);
         module.lessThan(DbId::events3, beyond, 0);
         module.max(DbId::events3, std::vector<char>{});
         module.greaterEqual(DbId::events3, last.first, last.first.size());
         module.greaterEqual(DbId::events3, beyond, 0);
      }
   }
   auto [status, said, output] = psitest(dir.path / "builds.wat", module);
   INFO(said);
   REQUIRE(status == 0);

   // What the module read
   for (const auto& block : blocks)
   {
      const auto num = block.header.blockNum;
      INFO("block " << num);
      for (std::size_t i = 0; i < block.transactions.size(); ++i)
         CHECK(output.error() == std::nullopt);
      if (num == 4)
         CHECK(output.events() == recordedEvents(recorded, 3));
      CHECK(output.events() == recordedEvents(recorded, num));
      if (num == 3)
      {
         CHECK(output.next() == std::optional{last.second});
         CHECK(output.next() == std::nullopt);
         CHECK(output.row() == std::optional{last});
         CHECK(output.row() == std::optional{last});
         CHECK(output.row() == std::optional{last});
         CHECK(output.row() == std::nullopt);
      }
   }
   CHECK(output.done());

   // What the chain's directory holds: the blocks the node made, with
   // their records and roots, and the node's state
   Stopped stopped{dir.path / "chain"};
   for (std::size_t i = 0; i < blocks.size(); ++i)
   {
      const auto num = blocks[i].header.blockNum;
      INFO("block " << num);
      auto [block, id] = stopped.block(num);
      CHECK(id == ids[i]);
      // (the record and the root are the file's)
      CHECK(block.failedEvents == blocks[i].failedEvents);
      CHECK(block.header.eventMerkleRoot == blocks[i].header.eventMerkleRoot);
   }
   CHECK(stopped.head() == ids.back());
   CHECK(stopped.events() == recordedEvents(recorded, 6));
   CHECK(stopped.events() == node.events());
   CHECK(psio::to_pssz(stopped.checksum()) == psio::to_pssz(node.checksum()));
   // (the chain did index: the databases are not empty)
   CHECK(!stopped.events()[0].empty());
   CHECK(!stopped.events()[1].empty());
   CHECK(!stopped.events()[2].empty());
}

// A block a test pushes by its stored row is run as a node runs a block
// it is given: held to its record of failed events, and indexed. The rows
// are of the node that made the recorded chain's blocks with state deltas.
// (A chain that did not index them would make another delta of block 3,
// and refuse block 4 for the delta its header names.)
TEST_CASE("a stored block a test pushes is indexed")
{
   REQUIRE(registered);
   const auto recorded = readVectors();
   const auto blocks   = blocksOf(recorded);
   REQUIRE(blocks.size() == 5);
   TempDirectory dir;

   Node node;
   node.makesDeltas = true;
   std::vector<Checksum256> ids;
   Module                   module;
   module.open(dir.path / "chain");
   for (const auto& block : blocks)
   {
      auto [made, id] = node.produce(timeOf(block), block.transactions);
      ids.push_back(id);
      module.pushStored(node.storedRow(block.header.blockNum));
   }
   module.events();
   auto [status, said, output] = psitest(dir.path / "pushes.wat", module);
   INFO(said);
   REQUIRE(status == 0);
   for (const auto& id : ids)
   {
      auto given = output.next();
      REQUIRE(given.has_value());
      CHECK(*given == std::vector<char>(id.begin(), id.end()));
   }
   CHECK(output.events() == recordedEvents(recorded, 6));
   CHECK(output.done());

   Stopped stopped{dir.path / "chain"};
   CHECK(stopped.head() == ids.back());
   CHECK(stopped.events() == node.events());
   CHECK(psio::to_pssz(stopped.checksum()) == psio::to_pssz(node.checksum()));

   // A row whose record is not the block's is refused as on a node: block
   // 3 with the record of two of its three failures
   {
      Node other;
      other.makesDeltas = true;
      other.produce(timeOf(blocks[0]), blocks[0].transactions);
      const auto genesis = other.storedRow(2);
      other.produce(timeOf(blocks[1]), blocks[1].transactions);
      auto block         = fromStored(other.storedRow(3));
      block.failedEvents = recordWith(12, {2, 6});
      const auto packed  = psio::to_pssz(block);
      Module     refused;
      refused.create();
      refused.pushStored(genesis);
      refused.pushStored(storedFromPacked(packed));
      auto [status, said, output] = psitest(dir.path / "refused.wat", refused);
      CHECK(status == 1);
      CHECK_THAT(said, Catch::Matchers::ContainsSubstring(
                           "event 10 of the block is not in its record of failed events and "
                           "failed in index service idxfail here"));
   }
}

// The row of the index settings (IndexConfigRow, a row of native), written
// by a test between blocks with kvPut and commitState, holds from the next
// block: the root service it names ends that block and gives the header
// its root, with or without a transaction, and a limit of no request to
// the thread of the services that cannot fail refuses a transaction that
// makes one. The node here writes the same rows to the state of its head
// between its blocks and comes to the same blocks.
TEST_CASE("a test chain has a root service and the limits")
{
   REQUIRE(registered);
   const auto recorded = readVectors();
   const auto blocks   = blocksOf(recorded);
   REQUIRE(blocks.size() == 5);
   TempDirectory dir;
   // (every transaction of the recorded chain makes a request to idxtree
   // on thread 1)
   const auto& genesis     = blocks[0];
   const auto& transaction = blocks[2].transactions.at(0);
   const auto  at          = [&](int seconds)
   { return blockTimeFrom(blocks[1].header.time + std::chrono::seconds{seconds}); };
   const AccountNumber tree{"idxtree"};
   const auto          key = psio::encode(psio::key{}, indexConfigKey());
   const IndexConfigRow named{.eventRootService = tree};
   const IndexConfigRow limited{.maxCannotFailEventsPerTransaction = 0, .eventRootService = tree};
   const Checksum256    zeros{};

   Node node;
   node.makesDeltas = true;
   std::vector<Checksum256>                ids;
   std::vector<std::optional<std::string>> errors;
   auto block = [&](std::optional<BlockTime>                            time,
                    const std::vector<psio::shared_pssz<Transaction>>& transactions)
   {
      auto [made, id] = node.produce(time, transactions, &errors);
      ids.push_back(id);
      return made;
   };
   Module module;
   module.open(dir.path / "chain");
   // The genesis block; then the row
   block(std::nullopt, genesis.transactions);
   module.start(genesis.header.time);
   for (const auto& t : genesis.transactions)
      module.push(t);
   module.finish();
   node.put(DbId::native, indexConfigKey(), named);
   module.put(DbId::native, key, psio::to_pssz(named));
   module.commit();
   // A block without a transaction; one with a transaction
   const auto empty = block(at(0), {});
   module.start(at(0));
   module.finish();
   const auto one = block(at(1), {transaction});
   module.start(at(1));
   module.push(transaction);
   module.finish();
   // The limit; then a block whose only transaction is refused
   node.put(DbId::native, indexConfigKey(), limited);
   module.put(DbId::native, key, psio::to_pssz(limited));
   module.commit();
   const auto none = block(at(2), {transaction});
   module.start(at(2));
   module.push(transaction);
   module.finish();
   auto [status, said, output] = psitest(dir.path / "settings.wat", module);
   INFO(said);
   REQUIRE(status == 0);

   // What the node came to: the root service ends every block from the
   // one after the row, and the last transaction was refused
   REQUIRE(errors.size() == genesis.transactions.size() + 2);
   CHECK(empty.header.eventMerkleRoot != zeros);
   CHECK(one.header.eventMerkleRoot != zeros);
   CHECK(one.header.eventMerkleRoot != empty.header.eventMerkleRoot);
   CHECK(one.transactions.size() == 1);
   CHECK(none.transactions.empty());
   CHECK(none.header.eventMerkleRoot != zeros);
   REQUIRE(errors.back().has_value());
   // and the test chain came to the same
   for (const auto& error : errors)
      CHECK(output.error() == error);
   CHECK(output.done());
   Stopped stopped{dir.path / "chain"};
   for (std::size_t i = 0; i < ids.size(); ++i)
   {
      INFO("block " << 2 + i);
      CHECK(stopped.block(2 + i).second == ids[i]);
   }
   CHECK(stopped.block(3).first.header.eventMerkleRoot == empty.header.eventMerkleRoot);
   CHECK(stopped.block(4).first.header.eventMerkleRoot == one.header.eventMerkleRoot);
   CHECK(stopped.block(5).first.header.eventMerkleRoot == none.header.eventMerkleRoot);
   CHECK(stopped.head() == ids.back());
   CHECK(stopped.events() == node.events());
}

// A test reads the events databases and writes none of them: only an
// index service writes there. And the numbers are 17 to 19: 16, the
// history index's, is not read this way.
TEST_CASE("a test writes no events database")
{
   using Catch::Matchers::ContainsSubstring;
   TempDirectory           dir;
   const std::vector<char> key{'k'}, value{'v'};
   int                     n = 0;
   auto run = [&](auto&& calls)
   {
      Module module;
      module.create();
      calls(module);
      return psitest(dir.path / ("writes-" + std::to_string(n++) + ".wat"), module);
   };
   for (DbId db : {DbId::events1, DbId::events2, DbId::events3})
   {
      INFO("database " << static_cast<std::uint32_t>(db));
      {
         auto [status, said, output] = run([&](Module& m) { m.put(db, key, value); });
         CHECK(status == 1);
         CHECK_THAT(said, ContainsSubstring("may not write this db, or must use another intrinsic"));
      }
      {
         auto [status, said, output] = run([&](Module& m) { m.remove(db, key); });
         CHECK(status == 1);
         CHECK_THAT(said, ContainsSubstring("may not write this db, or must use another intrinsic"));
      }
      // It is read, on a chain that has nothing yet
      {
         auto [status, said, output] = run(
             [&](Module& m)
             {
                m.get(db, key);
                m.all(db);
             });
         INFO(said);
         CHECK(status == 0);
         CHECK(output.next() == std::nullopt);
         CHECK(output.rows().empty());
         CHECK(output.done());
      }
   }
   {
      auto [status, said, output] =
          run([&](Module& m) { m.get(static_cast<DbId>(16), key); });
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring("may not read this db, or must use another intrinsic"));
   }
}

// A test's own calls after commitState. What it wrote is the head's state,
// and its next call reads and writes there: a row written and committed is
// read, written again and committed again without a block between, and is
// there after the next block and in the directory. (The tester kept the
// contexts its calls went through, whose session commitState had ended:
// the next call failed with "no database sessions active".)
TEST_CASE("a test reads and writes after commitState")
{
   REQUIRE(registered);
   const auto blocks = blocksOf(readVectors());
   REQUIRE(blocks.size() == 5);
   const auto&             genesis = blocks[0];
   TempDirectory           dir;
   const std::vector<char> key{'k'}, first{'1'}, second{'2', '2'};
   Module                  module;
   module.open(dir.path / "chain");
   module.start(genesis.header.time);
   for (const auto& t : genesis.transactions)
      module.push(t);
   module.finish();
   module.put(DbId::service, key, first);
   module.commit();
   module.get(DbId::service, key);
   module.put(DbId::service, key, second);
   module.get(DbId::service, key);
   module.commit();
   // (and with nothing written since: nothing to do)
   module.commit();
   module.get(DbId::service, key);
   module.start(blocks[1].header.time);
   module.finish();
   module.get(DbId::service, key);
   auto [status, said, output] = psitest(dir.path / "after-commit.wat", module);
   INFO(said);
   REQUIRE(status == 0);
   for (std::size_t i = 0; i < genesis.transactions.size(); ++i)
      CHECK(output.error() == std::nullopt);
   CHECK(output.next() == first);
   CHECK(output.next() == second);
   CHECK(output.next() == second);
   CHECK(output.next() == second);
   CHECK(output.done());
   Stopped stopped{dir.path / "chain"};
   CHECK(stopped.rows(DbId::service)[key] == second);
}

// A state that is not made by running its blocks is given the rows of the
// three events databases through two calls of their own: the loader of a
// snapshot file (programs/snapshot/load-snapshot.cpp), which empties the
// three and writes the rows the file has. Not while a block is built, and
// no other database through them.
TEST_CASE("a state that comes from a snapshot is given its events rows by two calls of their own")
{
   using Catch::Matchers::ContainsSubstring;
   REQUIRE(registered);
   const auto recorded = readVectors();
   const auto blocks   = blocksOf(recorded);
   REQUIRE(blocks.size() == 5);
   // (the chain's first block is the recorded one: it makes no index
   // request, and no later block here has a transaction)
   const auto&             genesis = blocks[0];
   const auto              time    = blocks[1].header.time;
   TempDirectory           dir;
   const std::vector<char> key{'k'}, other{'k', 0, 'l'}, value{'v'}, none;
   const std::vector<char> large(3000, 'x');
   const DbId              three[] = {DbId::events1, DbId::events2, DbId::events3};
   // The rows written are the state's: read between blocks, kept by
   // commitState, there after the next block, and read from the directory
   // when the chain is closed. clearEvents leaves the three without a row
   // and every other database as it is.
   {
      const auto chain = dir.path / "written";
      const auto more  = dir.path / "cleared";
      for (bool clears : {false, true})
      {
         INFO("clears: " << clears);
         Module module;
         module.open(clears ? more : chain);
         module.start(genesis.header.time);
         for (const auto& t : genesis.transactions)
            module.push(t);
         module.finish();
         module.events();
         module.putEvents(DbId::events1, key, value);
         module.putEvents(DbId::events1, other, none);
         module.putEvents(DbId::events3, key, large);
         // (a row is written again: the last value is the row's)
         module.putEvents(DbId::events3, key, value);
         module.put(DbId::writeOnly, key, value);
         module.commit();
         module.events();
         if (clears)
         {
            module.clearEvents();
            module.events();
            module.get(DbId::writeOnly, key);
            module.commit();
         }
         module.start(time);
         module.finish();
         module.events();
         auto [status, said, output] =
             psitest(dir.path / (clears ? "cleared.wat" : "written.wat"), module);
         INFO(said);
         REQUIRE(status == 0);
         const std::array<Node::Rows, 3> written{
             Node::Rows{{key, value}, {other, none}}, Node::Rows{}, Node::Rows{{key, value}}};
         const std::array<Node::Rows, 3> empty;
         for (std::size_t i = 0; i < genesis.transactions.size(); ++i)
            CHECK(output.error() == std::nullopt);
         CHECK(output.events() == empty);
         CHECK(output.events() == written);
         if (clears)
         {
            CHECK(output.events() == empty);
            CHECK(output.next() == value);
         }
         CHECK(output.events() == (clears ? empty : written));
         CHECK(output.done());
         Stopped stopped{clears ? more : chain};
         CHECK(stopped.events() == (clears ? empty : written));
      }
   }
   int  n   = 0;
   auto run = [&](auto&& calls)
   {
      Module module;
      module.create();
      calls(module);
      return psitest(dir.path / ("loader-" + std::to_string(n++) + ".wat"), module);
   };
   // No other database: not one a test writes with kvPut, not the history
   // index's, not a number beside the three
   for (std::uint32_t db : {0u, 1u, 2u, 3u, 16u, 20u, 65u})
   {
      INFO("database " << db);
      auto [status, said, output] =
          run([&](Module& m) { m.putEvents(static_cast<DbId>(db), key, value); });
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring("not the events database of an index thread"));
   }
   // Not while a block is built
   for (DbId db : three)
   {
      INFO("database " << static_cast<std::uint32_t>(db));
      auto [status, said, output] = run(
          [&](Module& m)
          {
             m.start(time);
             m.putEvents(db, key, value);
          });
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring("may not write this db while building a block"));
   }
   {
      auto [status, said, output] = run(
          [&](Module& m)
          {
             m.start(time);
             m.clearEvents();
          });
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring("may not write this db while building a block"));
   }
}
