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
// The twin of rust/node/psitest/tests/stored_block.rs.

#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/Prover.hpp>
#include <psibase/Socket.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/blockStore.hpp>
#include <psibase/serviceEntry.hpp>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include <sys/wait.h>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <sstream>

#include "TempDirectory.hpp"

using namespace psibase;

namespace
{
   // (module
   //   (memory 1)
   //   (func (export "start") (param i64))
   //   (func (export "called") (param i64 i64)))
   const unsigned char transactWasm[] = {
       0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
       // types: (i64) -> (), (i64, i64) -> ()
       0x01, 0x0a, 0x02, 0x60, 0x01, 0x7e, 0x00, 0x60, 0x02, 0x7e, 0x7e, 0x00,
       // functions: of type 0 and of type 1
       0x03, 0x03, 0x02, 0x00, 0x01,
       // memory: one page
       0x05, 0x03, 0x01, 0x00, 0x01,
       // exports: "start" is function 0, "called" is function 1
       0x07, 0x12, 0x02, 0x05, 's', 't', 'a', 'r', 't', 0x00, 0x00, 0x06, 'c', 'a', 'l', 'l', 'e',
       'd', 0x00, 0x01,
       // code: two empty bodies
       0x0a, 0x07, 0x02, 0x02, 0x00, 0x0b, 0x02, 0x00, 0x0b};

   // The stored rows of blocks 2 (genesis) and 3 (empty) of a new chain
   std::vector<std::vector<char>> rowsOf(const std::filesystem::path& dir)
   {
      ExecutionContext::registerHostFunctions();
      SharedDatabase database{dir / "source", {1ull << 27, 1ull << 27, 1ull << 27, 1ull << 27}};
      WasmCache      cache{16};
      SystemContext  system{database,
                            cache,
                            {},
                            std::make_shared<WatchdogManager>(),
                            std::make_shared<Sockets>(database)};
      auto           writer = database.createWriter();
      std::vector<std::vector<char>> rows;
      for (BlockNum num = 2; num <= 3; ++num)
      {
         BlockContext bc{system, database.getHead(), writer, true};
         // (no start-of-block transaction: block 3 has no transaction at
         // all, and `transact` here has no entry for one)
         bc.start();
         if (num == 2)
         {
            GenesisActionData data;
            data.services.push_back(
                {.service   = transactionServiceNum,
                 .flags     = CodeRow::isPrivileged,
                 .vmType    = 0,
                 .vmVersion = 1,
                 .code      = {reinterpret_cast<const char*>(transactWasm),
                               reinterpret_cast<const char*>(transactWasm) + sizeof(transactWasm)}});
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
         rows.emplace_back(row->begin(), row->end());
      }
      return rows;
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

   // A module that makes a chain and pushes the rows in order. After each
   // it reads the id back and holds its first four bytes to the block's
   // number; at the end it reads the last block's row from the chain's own
   // block log and holds its length to the row pushed. Exits 0, or with
   // the number of the step that failed.
   std::string moduleOf(const std::vector<std::vector<char>>& rows)
   {
      std::string wat = R"((module
  (import "psibase" "createChain" (func $create (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "pushStoredBlock" (func $push (param i32 i32 i32) (result i32)))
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
      REQUIRE(at < 4 * 65536);
      // the key of the last block in the block log: its number, most
      // significant byte first
      const auto        last = static_cast<std::uint32_t>(1 + rows.size());
      const std::string key{static_cast<char>(last >> 24), static_cast<char>(last >> 16),
                            static_cast<char>(last >> 8), static_cast<char>(last)};
      wat += "  (data (i32.const 64) \"" + dataOf(key) + "\")\n";
      wat += R"(  (func (export "_start") (local $c i32)
    (local.set $c (call $create (i64.const 134217728) (i64.const 134217728)
                                (i64.const 134217728) (i64.const 134217728)))
)";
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
      const auto len = places.empty() ? std::size_t{0} : places.back().second;
      wat += "    ;; DbId::blockLog is 3\n"
             "    (if (i32.ne (call $get (local.get $c) (i32.const 3) (i32.const 64) (i32.const 4)) "
             "(i32.const " +
             std::to_string(len) + "))\n      (then (call $exit (i32.const 99))))\n"
             "    (call $exit (i32.const 0))))\n";
      return wat;
   }

   struct Run
   {
      int         status;
      std::string said;
   };
   // psitest on the module: how it ended and what it wrote to stderr
   Run psitest(const std::filesystem::path& module)
   {
      const char* exe = std::getenv("PSITEST_EXECUTABLE");
      REQUIRE(exe != nullptr);
      const auto        err     = module.string() + ".stderr";
      const std::string command = "env -u PSITEST_TIMEOUT -u PSITEST_DEBUG_MODULE '" +
                                  std::string(exe) + "' '" + module.string() +
                                  "' < /dev/null > /dev/null 2> '" + err + "'";
      const int         result = std::system(command.c_str());
      std::ifstream     in{err, std::ios::binary};
      std::stringstream said;
      said << in.rdbuf();
      return {WIFEXITED(result) ? WEXITSTATUS(result) : -1, said.str()};
   }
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
      CHECK_THAT(said, ContainsSubstring("block previous does not match expected"));
   }

   // L3: the genesis row with a header that is not exactly a packed
   // header is refused, and so is a row with a byte after its last part.
   // The header of this genesis block has two places (newConsensus and
   // authCode; the two after them are absent and the packing ends before
   // them). With `more` places after those, each holding nothing:
   //
   // - one more (the Rust test's row): the place of previousDelta is
   //   there and empty, where the packing has no place. No reader takes
   //   these bytes as a header (`fourPlacesFourthEmpty` of
   //   doc/consensus/vectors/block-header-v2.json is the same form).
   // - three more: the fifth is a place this program has no member for.
   //   A reader that skips what it does not know reads the same header
   //   from them (`fivePlacesFourthAndFifthEmpty`), and they are not what
   //   packing that header gives.
   const auto        stored = storedHeaderBytes(rows[0]);
   std::vector<char> header{stored.begin(), stored.end()};
   const auto        fixed = le32(header, 0);
   REQUIRE(fixed == 156 + 2 * 4);
   for (std::size_t more : {1, 3})
   {
      INFO(more << " more places");
      std::vector<char> longer;
      putLe32(longer, fixed + 4 * more);
      longer.insert(longer.end(), header.begin() + 4, header.begin() + 4 + 156);
      for (std::size_t at = 4 + 156; at < 4 + fixed; at += 4)
         putLe32(longer, le32(header, at) + 4 * more);
      for (std::size_t i = 0; i < more; ++i)
         putLe32(longer, header.size() - 4 + 4 * more);
      longer.insert(longer.end(), header.begin() + 4 + fixed, header.end());
      const bool aReaderThatSkipsReadsIt =
          psio::validate_pssz<BlockHeader>(std::span<const char>{longer}).ok();
      CHECK(aReaderThatSkipsReadsIt == (more == 3));
      if (aReaderThatSkipsReadsIt)
         CHECK(psio::to_pssz(psio::from_pssz<BlockHeader>(std::span<const char>{longer})) ==
               header);
      CHECK(!isExactPssz<BlockHeader>(std::span<const char>{longer}));
      std::vector<char> notExact{1};
      putLe32(notExact, longer.size());
      notExact.insert(notExact.end(), longer.begin(), longer.end());
      notExact.insert(notExact.end(), rows[0].begin() + 5 + header.size(), rows[0].end());
      auto [status, said] = run("not-exact-" + std::to_string(more) + ".wat", {notExact});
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
