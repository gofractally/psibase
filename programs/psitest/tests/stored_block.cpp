// pushStoredBlock: a test pushes a block to a chain given the row a block
// log stores it in (what kvGetRaw of the block log returns on another
// chain). The row goes the way a row of a node's block log does: held to
// its exact packing (L3 of doc/consensus/header-v2.md), its id the hash of
// the header's bytes in the row (L2), and run on the head.
//
// The rows are of a chain this test makes with the node's library: a
// genesis block with a `transact` that does nothing, and an empty block.
// A module then pushes them to a chain of the tester, in a psitest
// process ($PSITEST_EXECUTABLE).
//
// State deltas (doc/consensus/state-deltas.md): the source chain makes
// them as a node does, so the header of its second block names the delta
// of its first, and a tester's chain makes them too: of the blocks it is
// given and of the blocks it builds. The second half of this file holds a
// tester's chain to that.
//
// The twin of rust/node/psitest/tests/stored_block.rs.

#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/Prover.hpp>
#include <psibase/Socket.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/blockStore.hpp>
#include <psibase/log.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/stateDelta.hpp>
#include <psibase/stateDeltaMerger.hpp>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include <sys/wait.h>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <optional>
#include <sstream>

#include "TempDirectory.hpp"

using namespace psibase;

namespace
{
   // (module
   //   (memory 1)
   //   (func (export "start") (param i64))
   //   (func (export "called") (param i64 i64 i64 i32 i32)))
   // (the entry points a service has since the host API of
   // doc/consensus/host-api.json: PsizamPolicy.cpp refuses a module whose
   // `called` is of another type when its code is stored)
   const unsigned char transactWasm[] = {0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
                                         // types: (i64) -> (), (i64, i64, i64, i32, i32) -> ()
                                         0x01, 0x0d, 0x02, 0x60, 0x01, 0x7e, 0x00, 0x60, 0x05, 0x7e,
                                         0x7e, 0x7e, 0x7f, 0x7f, 0x00,
                                         // functions: of type 0 and of type 1
                                         0x03, 0x03, 0x02, 0x00, 0x01,
                                         // memory: one page
                                         0x05, 0x03, 0x01, 0x00, 0x01,
                                         // exports: "start" is function 0, "called" is function 1
                                         0x07, 0x12, 0x02, 0x05, 's', 't', 'a', 'r', 't', 0x00,
                                         0x00, 0x06, 'c', 'a', 'l', 'l', 'e', 'd', 0x00, 0x01,
                                         // code: two empty bodies
                                         0x0a, 0x07, 0x02, 0x02, 0x00, 0x0b, 0x02, 0x00, 0x0b};

   const storage::database_config sizes{1ull << 27, 1ull << 27, 1ull << 27, 1ull << 27};

   // Blocks 2 (genesis) to `last` (empty ones) of a new chain in
   // `directory`, made with the node's library: their stored rows, their
   // ids, and (a chain that makes state deltas) what names the delta of
   // each.
   struct Source
   {
      std::vector<std::vector<char>> rows;
      std::vector<Checksum256>       ids;
      std::vector<StateDeltaRef>     deltas;
   };
   // `deltas`: as a node makes its blocks, so the header of block 3 names
   // the delta of block 2 and each block's entry names its own. Without:
   // as a chain made before there were deltas, whose entries name none.
   Source sourceOf(const std::filesystem::path& directory, bool deltas = true, BlockNum last = 3)
   {
      ExecutionContext::registerHostFunctions();
      SharedDatabase database{directory, sizes};
      WasmCache      cache{16};
      SystemContext  system{database,
                            cache,
                            {},
                            std::make_shared<WatchdogManager>(),
                            std::make_shared<Sockets>(database)};
      auto           writer = database.createWriter();
      Source         result;
      for (BlockNum num = 2; num <= last; ++num)
      {
         BlockContext bc{system, database.getHead(), writer, true};
         if (deltas)
         {
            bc.makeDelta = true;
            if (!result.deltas.empty())
               bc.previousDelta = result.deltas.back();
         }
         // (no start-of-block transaction: the blocks after the first have
         // no transaction at all, and `transact` here has no entry for one)
         bc.start();
         if (num == 2)
         {
            GenesisActionData data;
            data.services.push_back(genesisServiceOfModule(
                transactionServiceNum, CodeRow::isPrivileged, 1,
                std::span<const char>{reinterpret_cast<const char*>(transactWasm), sizeof(transactWasm)}));
            Transaction transaction;
            transaction.actions.push_back(Action{.rawData = psio::to_pssz(data)});
            SignedTransaction trx;
            trx.transaction = psio::shared_pssz<Transaction>{transaction};
            TransactionTrace trace;
            bc.pushTransaction(std::move(trx), trace, std::nullopt, false, true);
            REQUIRE_FALSE(trace.error.has_value());
         }
         auto [revision, id] = bc.writeRevision(FixedProver{{}}, Claim{});
         database.setHead(*writer, revision);
         Database db{database, revision};
         auto     session = db.startRead();
         auto     row     = db.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
         REQUIRE(!!row);
         REQUIRE(storedBlockId(*row) == id);
         result.rows.emplace_back(row->begin(), row->end());
         result.ids.push_back(id);
         if (deltas)
            result.deltas.push_back(bc.deltaRef);
      }
      return result;
   }
   std::vector<std::vector<char>> rowsOf(const std::filesystem::path& dir)
   {
      return sourceOf(dir / "source").rows;
   }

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

   std::uint32_t le32(std::span<const char> bytes, std::size_t at)
   {
      std::uint32_t value;
      std::memcpy(&value, bytes.data() + at, 4);
      return value;
   }
   void putLe32(std::vector<char>& out, std::size_t n)
   {
      for (int i = 0; i < 4; ++i)
         out.push_back(static_cast<char>(n >> (8 * i)));
   }

   // What a module does: it makes a chain (a temporary one, or one in a
   // directory: a new one, or one that is there), pushes the rows in order,
   // and then has the chain build `blocks` empty blocks of its own.
   struct Program
   {
      std::vector<std::vector<char>>       rows;
      std::optional<std::filesystem::path> directory;
      bool                                 create = true;
      unsigned                             blocks = 0;
   };

   // The module of a program. After each row it reads the id back and holds
   // its first four bytes to the block's number; after the last it reads
   // that block's row from the chain's own block log and holds its length
   // to the row pushed. Exits 0, or with the number of the step that
   // failed.
   std::string moduleOf(const Program& program)
   {
      const auto&                                      rows = program.rows;
      std::string                                      wat  = R"((module
  (import "psibase" "createChain" (func $create (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "openChain" (func $open (param i32 i32 i32 i64 i32) (result i32)))
  (import "psibase" "pushStoredBlock" (func $push (param i32 i32 i32) (result i32)))
  (import "psibase" "startBlock" (func $start (param i32 i32 i64 i32 i32)))
  (import "psibase" "finishBlock" (func $finish (param i32)))
  (import "psibase" "kvGet" (func $get (param i32 i32 i32 i32) (result i32)))
  (import "psibase" "getResult" (func $result (param i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 4)
)";
      std::size_t                                      at = 1024;
      std::vector<std::pair<std::size_t, std::size_t>> places;
      for (const auto& row : rows)
      {
         wat += "  (data (i32.const " + std::to_string(at) + ") \"" + dataOf(row) + "\")\n";
         places.push_back({at, row.size()});
         at += row.size() + 16;
      }
      // the directory's path, and the four sizes of a database (2^27 each)
      const auto path    = program.directory ? program.directory->string() : std::string{};
      const auto pathAt  = at;
      const auto sizesAt = (at + path.size() + 16 + 7) & ~std::size_t{7};
      wat += "  (data (i32.const " + std::to_string(pathAt) + ") \"" + dataOf(path) + "\")\n";
      {
         std::string four;
         for (int i = 0; i < 4; ++i)
            four += std::string{0, 0, 0, 8, 0, 0, 0, 0};
         wat += "  (data (i32.const " + std::to_string(sizesAt) + ") \"" + dataOf(four) + "\")\n";
      }
      at = sizesAt + 32;
      REQUIRE(at < 4 * 65536);
      // the key of the last block in the block log: its number, most
      // significant byte first
      const auto        last = static_cast<std::uint32_t>(1 + rows.size());
      const std::string key{static_cast<char>(last >> 24), static_cast<char>(last >> 16),
                            static_cast<char>(last >> 8), static_cast<char>(last)};
      wat += "  (data (i32.const 64) \"" + dataOf(key) + "\")\n";
      wat += "  (func (export \"_start\") (local $c i32)\n";
      if (!program.directory)
         wat += R"(    (local.set $c (call $create (i64.const 134217728) (i64.const 134217728)
                                (i64.const 134217728) (i64.const 134217728)))
)";
      else
         // (oflags: create and exclusive, or neither; rights: read and write)
         wat += "    (local.set $c (call $open (i32.const " + std::to_string(pathAt) +
                ") (i32.const " + std::to_string(path.size()) + ") (i32.const " +
                (program.create ? "5" : "0") + ") (i64.const 66) (i32.const " +
                std::to_string(sizesAt) + ")))\n";
      for (std::size_t i = 0; i < places.size(); ++i)
      {
         const auto num  = static_cast<std::uint32_t>(2 + i);
         const auto step = 10 * (i + 1);
         // the id's first four bytes are the number, most significant
         // first: as the module loads them, least significant first
         const std::uint32_t firstWord = ((num & 0xff) << 24) | ((num & 0xff00) << 8) |
                                         ((num >> 8) & 0xff00) | (num >> 24);
         wat += "    (if (i32.ne (call $push (local.get $c) (i32.const " +
                std::to_string(places[i].first) + ") (i32.const " +
                std::to_string(places[i].second) + ")) (i32.const 32))\n      (then (call $exit (i32.const " +
                std::to_string(step) + "))))\n";
         wat += "    (if (i32.ne (call $result (i32.const 128) (i32.const 32) (i32.const 0)) "
                "(i32.const 32))\n      (then (call $exit (i32.const " +
                std::to_string(step + 1) + "))))\n";
         wat += "    (if (i32.ne (i32.load (i32.const 128)) (i32.const " +
                std::to_string(firstWord) + "))\n      (then (call $exit (i32.const " +
                std::to_string(step + 2) + "))))\n";
      }
      if (!places.empty())
         wat +=
             "    ;; DbId::blockLog is 3\n"
             "    (if (i32.ne (call $get (local.get $c) (i32.const 3) (i32.const 64) (i32.const "
             "4)) "
             "(i32.const " +
             std::to_string(places.back().second) +
             "))\n      (then (call $exit (i32.const 99))))\n";
      // The chain's own blocks: empty ones, a second apart, after any time
      // a block of this test has (no producer, term 0, nothing committed)
      for (unsigned i = 0; i < program.blocks; ++i)
      {
         wat += "    (call $start (local.get $c) (i32.const " + std::to_string(i + 60) +
                ") (i64.const 0) (i32.const 0) (i32.const 0))\n"
                "    (call $finish (local.get $c))\n";
      }
      wat += "    (call $exit (i32.const 0))))\n";
      return wat;
   }
   std::string moduleOf(const std::vector<std::vector<char>>& rows)
   {
      return moduleOf(Program{.rows = rows});
   }

   struct Run
   {
      int         status;
      std::string said;
   };
   // psitest on the module: how it ended and what it wrote to stderr.
   // `temporary`: where the process makes its temporary files (TMPDIR).
   Run psitest(const std::filesystem::path& module, const std::filesystem::path& temporary = {})
   {
      const char* exe = std::getenv("PSITEST_EXECUTABLE");
      REQUIRE(exe != nullptr);
      const auto        err     = module.string() + ".stderr";
      const std::string command =
          "env -u PSITEST_TIMEOUT -u PSITEST_DEBUG_MODULE " +
          (temporary.empty() ? std::string{} : "TMPDIR='" + temporary.string() + "' ") + "'" +
          std::string(exe) + "' '" + module.string() + "' < /dev/null > /dev/null 2> '" + err + "'";
      const int         result = std::system(command.c_str());
      std::ifstream     in{err, std::ios::binary};
      std::stringstream said;
      said << in.rdbuf();
      return {WIFEXITED(result) ? WEXITSTATUS(result) : -1, said.str()};
   }

   // A directory no process has open, as this test reads it
   struct Stopped
   {
      SharedDatabase database;
      WriterPtr      writer = database.createWriter();
      explicit Stopped(const std::filesystem::path& directory)
          : database{directory, sizes, storage::open_mode::read_only}
      {
      }
      // The id of the head block
      Checksum256 head()
      {
         Database db{database, database.getHead()};
         auto     session = db.startRead();
         auto     status  = db.kvGet<StatusRow>(StatusRow::db, statusKey());
         REQUIRE(!!status);
         REQUIRE(!!status->head);
         return status->head->blockId;
      }
      // The stored row of a block of the block log
      std::vector<char> row(BlockNum num)
      {
         Database db{database, database.getHead()};
         auto     session = db.startRead();
         auto     row     = db.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
         REQUIRE(!!row);
         return {row->begin(), row->end()};
      }
      // What the block's entry in the fork database names as its delta
      std::optional<StateDeltaRef> named(const Checksum256& id)
      {
         return database.getDeltaRef(*writer, id);
      }
      // What the block's delta file names, if the file is there: the id
      // and size of its bytes
      std::optional<StateDeltaRef> kept(const Checksum256& id)
      {
         const auto file =
             state_delta::blockDeltaFile(state_delta::deltasDirectory(database.directory()), id);
         std::ifstream in{file, std::ios::binary};
         if (!in)
            return std::nullopt;
         const std::vector<unsigned char> bytes((std::istreambuf_iterator<char>(in)),
                                                std::istreambuf_iterator<char>());
         const auto                       ref = state_delta::fileId(bytes).ref;
         return StateDeltaRef{ref.id, ref.size};
      }
   };
}  // namespace

TEST_CASE("a test pushes blocks given their stored rows")
{
   using Catch::Matchers::ContainsSubstring;
   TempDirectory dir;
   const auto    rows = rowsOf(dir.path);
   REQUIRE(rows.size() == 2);
   auto run = [&](const std::string& name, const std::vector<std::vector<char>>& rows)
   {
      const auto path = dir.path / name;
      std::ofstream{path, std::ios::binary} << moduleOf(rows);
      return psitest(path);
   };

   // The rows as they are: both blocks are pushed, each id carries its
   // number, and the chain's block log has the last row at its length.
   {
      auto [status, said] = run("as-stored.wat", rows);
      INFO(said);
      CHECK(status == 0);
      CHECK(said.find("std::exception") == std::string::npos);
   }

   // The second block first: it does not follow the chain's head.
   {
      auto [status, said] = run("out-of-order.wat", {rows[1]});
      CHECK(status == 1);
      // (The first thing it fails: its header names the delta of block 2,
      // and the chain has no block before it.)
      CHECK_THAT(said, ContainsSubstring("the state delta of block 2 is not the one the header "
                                         "of block 3 names: this node made none"));
   }

   // The header of this genesis block has five places (newConsensus,
   // authCode, previousDelta, deltaSet and deploymentRoot): the last is
   // that of deploymentRoot, which every header a node takes has, and its
   // 32 bytes are the header's last. The row with other bytes where its
   // header is:
   const auto        stored = storedHeaderBytes(rows[0]);
   std::vector<char> header{stored.begin(), stored.end()};
   const auto        fixed = le32(header, 0);
   REQUIRE(fixed == 152 + 5 * 4);
   REQUIRE(psio::from_pssz<BlockHeader>(std::span<const char>{header}).deploymentRoot.has_value());
   const auto rowWith = [&](const std::vector<char>& other)
   {
      std::vector<char> row{1};
      putLe32(row, other.size());
      row.insert(row.end(), other.begin(), other.end());
      row.insert(row.end(), rows[0].begin() + 5 + header.size(), rows[0].end());
      return row;
   };

   // A malformed header (not L3): without the 32 bytes of the root the
   // fifth place holds nothing, and a member that is absent at the end
   // has no place, so no reader takes these bytes as a header (as
   // `fourPlacesFourthEmpty` of doc/consensus/vectors/block-header-v2.json,
   // one member later).
   {
      const std::vector<char> malformed{header.begin(), header.end() - 32};
      CHECK(!psio::validate_pssz<BlockHeader>(std::span<const char>{malformed}).ok());
      auto [status, said] = run("malformed-header.wat", {rowWith(malformed)});
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring("not a stored block: its header is not a header"));
   }

   // L3: one more place that holds nothing, a sixth, which this program
   // has no member for (`sixthEmptyAfterDeploymentRoot` of the vectors is
   // the form). A reader that skips what it does not know reads the first
   // block's header from it; it is not what packing that header gives,
   // and the row is refused. So is a row with a byte after its last part.
   {
      std::vector<char> longer;
      putLe32(longer, fixed + 4);
      longer.insert(longer.end(), header.begin() + 4, header.begin() + 4 + 152);
      for (std::size_t at = 4 + 152; at < 4 + fixed; at += 4)
         putLe32(longer, le32(header, at) + 4);
      putLe32(longer, header.size());
      longer.insert(longer.end(), header.begin() + 4 + fixed, header.end());
      REQUIRE(psio::validate_pssz<BlockHeader>(std::span<const char>{longer}).ok());
      CHECK(psio::to_pssz(psio::from_pssz<BlockHeader>(std::span<const char>{longer})) == header);
      CHECK(!isExactPssz<BlockHeader>(std::span<const char>{longer}));
      auto [status, said] = run("not-exact.wat", {rowWith(longer)});
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring("not a stored block: its header is not a header"));
   }
   {
      auto trailing = rows[0];
      trailing.push_back(7);
      auto [status, said] = run("trailing.wat", {trailing});
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring("not a stored block: "));
   }
}

// A chain a test writes to a directory is one a node starts on: the head's
// entry in the fork database names the head's state delta (what the header
// of the next block carries), and the delta is in its file beside the
// database.
TEST_CASE("the head of a chain a test wrote names its state delta")
{
   TempDirectory dir;
   const auto    source = sourceOf(dir.path / "source");
   REQUIRE(source.rows.size() == 2);
   CHECK(!fromStored(source.rows[0]).header.previousDelta);
   CHECK(fromStored(source.rows[1]).header.previousDelta == std::optional{source.deltas[0]});

   const auto chain = dir.path / "chain";
   const auto path  = dir.path / "to-a-directory.wat";
   std::ofstream{path, std::ios::binary}
       << moduleOf(Program{.rows = source.rows, .directory = chain});
   auto [status, said] = psitest(path);
   INFO(said);
   REQUIRE(status == 0);

   Stopped stopped{chain};
   CHECK(stopped.head() == source.ids[1]);
   // (the same block run on the same state: the same delta)
   CHECK(stopped.named(source.ids[1]) == std::optional{source.deltas[1]});
   // The delta of each block is in its file
   for (std::size_t i = 0; i < 2; ++i)
   {
      INFO("block " << 2 + i);
      CHECK(stopped.kept(source.ids[i]) == std::optional{source.deltas[i]});
   }
}

// The blocks a test's chain builds itself are made as a node makes its
// blocks: each header names the delta of the block before, each entry
// names the block's own, and each delta is in its file.
TEST_CASE("the blocks a test chain builds carry their state deltas")
{
   TempDirectory dir;
   const auto    source = sourceOf(dir.path / "source");
   auto          run    = [&](const std::string& name, const Program& program,
                  const std::filesystem::path& temporary = {})
   {
      const auto path = dir.path / name;
      std::ofstream{path, std::ios::binary} << moduleOf(program);
      return psitest(path, temporary);
   };

   // The genesis block as it is stored, then three blocks of the chain's
   const auto made = dir.path / "made";
   {
      auto [status, said] =
          run("builds.wat", Program{.rows = {source.rows[0]}, .directory = made, .blocks = 3});
      INFO(said);
      REQUIRE(status == 0);
   }
   std::vector<std::vector<char>> rows;
   std::vector<Checksum256>       ids;
   // (what names each block's delta: the id and the size of its file)
   std::vector<std::optional<StateDeltaRef>> deltas;
   {
      Stopped stopped{made};
      for (BlockNum num = 2; num <= 5; ++num)
      {
         INFO("block " << num);
         rows.push_back(stopped.row(num));
         ids.push_back(storedBlockId(rows.back()));
         // The block's delta is in its file
         deltas.push_back(stopped.kept(ids.back()));
         REQUIRE(deltas.back().has_value());
         // The header names the delta of the block before (the first
         // block of a chain names none)
         const auto header = fromStored(rows.back()).header;
         if (num == 2)
            CHECK(!header.previousDelta);
         else
            CHECK(header.previousDelta == deltas[deltas.size() - 2]);
      }
      // The head's entry names the head's delta. (The head of a test's
      // chain is irreversible: the entries of the blocks before it are
      // not kept.)
      CHECK(stopped.head() == ids.back());
      CHECK(stopped.named(ids.back()) == deltas.back());
      CHECK(deltas[0] == std::optional{source.deltas[0]});
   }

   // Another chain is given those blocks and runs them, as a node runs
   // the blocks it is given: each is taken only if its header names the
   // delta that chain made of the block before, and the deltas it makes
   // are the ones the first chain made
   const auto again = dir.path / "again";
   {
      auto [status, said] = run("runs.wat", Program{.rows = rows, .directory = again});
      INFO(said);
      REQUIRE(status == 0);
      Stopped stopped{again};
      CHECK(stopped.head() == ids.back());
      CHECK(stopped.named(ids.back()) == deltas.back());
      for (std::size_t i = 0; i < ids.size(); ++i)
      {
         INFO("block " << 2 + i);
         CHECK(stopped.kept(ids[i]) == deltas[i]);
      }
   }

   // A block whose header does not name the delta the chain made of the
   // block before is not taken (rule 5): the second block of a chain that
   // made no deltas, which follows the same first block
   {
      const auto plain = sourceOf(dir.path / "plain", false);
      REQUIRE(plain.ids[0] == source.ids[0]);
      REQUIRE(plain.ids[1] != source.ids[1]);
      auto [status, said] = run("names-none.wat", Program{.rows = {source.rows[0], plain.rows[1]},
                                                          .directory = dir.path / "names-none"});
      CHECK(status == 1);
      CHECK_THAT(said, Catch::Matchers::ContainsSubstring(
                           "the state delta of block 2 is not the one the header of block 3 "
                           "names: this node made "));
      CHECK_THAT(said, Catch::Matchers::ContainsSubstring(", the header names none"));
   }

   // A chain goes on from a directory that is there: one the node's
   // library made, whose head's entry names the head's delta
   {
      auto [status, said] = run(
          "goes-on.wat", Program{.directory = dir.path / "source", .create = false, .blocks = 1});
      INFO(said);
      REQUIRE(status == 0);
      Stopped    stopped{dir.path / "source"};
      const auto row    = stopped.row(4);
      const auto header = fromStored(row).header;
      CHECK(header.previous == source.ids[1]);
      CHECK(header.previousDelta == std::optional{source.deltas[1]});
      CHECK(stopped.head() == storedBlockId(row));
      CHECK(stopped.named(stopped.head()).has_value());
      CHECK(stopped.kept(stopped.head()) == stopped.named(stopped.head()));
   }

   // A temporary chain makes its deltas too, in files that go with it:
   // nothing is left where the process made its temporary files
   {
      const auto temporary = dir.path / "tmp";
      std::filesystem::create_directory(temporary);
      auto [status, said] =
          run("temporary.wat", Program{.rows = {source.rows[0]}, .blocks = 2}, temporary);
      INFO(said);
      CHECK(status == 0);
      CHECK(std::filesystem::is_empty(temporary));
   }
}

// Rule 6 of section 1: a chain whose head's entry names no state delta
// builds nothing on that head and runs nothing on it, as a node does not.
TEST_CASE("a test chain builds nothing on a head whose entry names no state delta")
{
   using Catch::Matchers::ContainsSubstring;
   TempDirectory dir;
   // (a chain as one was made before there were deltas; and the same chain
   // a block further, for the row of the block that follows its head)
   const auto plain   = sourceOf(dir.path / "plain", false);
   const auto further = sourceOf(dir.path / "further", false, 4);
   REQUIRE(further.ids[1] == plain.ids[1]);
   {
      Stopped stopped{dir.path / "plain"};
      REQUIRE(stopped.head() == plain.ids[1]);
      REQUIRE(!stopped.named(plain.ids[1]));
   }
   const auto refusal =
       "this node has no reference of the state delta of block " + loggers::to_string(plain.ids[1]);
   auto run = [&](const std::string& name, const Program& program)
   {
      const auto path = dir.path / name;
      std::ofstream{path, std::ios::binary} << moduleOf(program);
      return psitest(path);
   };
   // It builds no block
   {
      auto [status, said] =
          run("builds.wat", Program{.directory = dir.path / "plain", .create = false, .blocks = 1});
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring(refusal));
   }
   // It runs no block it is given: not the block that follows its head
   {
      auto [status, said] =
          run("runs.wat",
              Program{.rows = {further.rows[2]}, .directory = dir.path / "plain", .create = false});
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring(refusal));
   }
   // The head is what it was
   {
      Stopped stopped{dir.path / "plain"};
      CHECK(stopped.head() == plain.ids[1]);
   }
}
