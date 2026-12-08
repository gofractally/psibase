#include <services/system/BlockLogRow.hpp>
#include <services/system/Db.hpp>

#include <catch2/catch_test_macros.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/blockStore.hpp>
#include <psio/to_hex.hpp>
#include <services/user/Nop.hpp>

#include <algorithm>

#include "StoredRowVectors.hpp"

using namespace psibase;
using namespace UserService;
using namespace SystemService;

// The block log's rows are given to no service; a block's header is public
// and `db` reads it for anybody (gofractally/psibase#2446). What `db` hands
// out is checked where a service asks for it, over HTTP, in Explorer's
// tests: a transaction may not read the block log at all.

namespace
{
   // A row of the block log is a stored block (psibase/blockStore.hpp),
   // not a block's PSSZ.
   bool hasBlock(TestChain& t, BlockNum num)
   {
      return !!t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
   }

   Block storedBlock(TestChain& t, BlockNum num)
   {
      auto row = t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
      REQUIRE(!!row);
      return fromStored(*row);
   }

   BlockNum headNum(TestChain& t)
   {
      return t.kvGet<StatusRow>(StatusRow::db, statusKey()).value().head.value().header.blockNum;
   }
   // Asks `db` for a handle on the block log as `sender`, in a transaction
   auto openBlockLog(TestChain& t, AccountNumber sender, KvMode mode = KvMode::read)
   {
      Action act{.sender  = sender,
                 .service = Db::service,
                 .method  = MethodNumber{"open"},
                 .rawData = psio::to_pssz(std::tuple{DbId::blockLog, std::vector<char>{}, mode})};
      return TraceResult{t.pushTransaction(t.makeTransaction({std::move(act)}))};
   }
}  // namespace

TEST_CASE("rows of the block log are given to no service")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice");
   for (auto mode : {KvMode::read, KvMode::write, KvMode::readWrite})
   {
      CHECK(openBlockLog(t, alice, mode).failed("alice cannot open db blockLog"));
      CHECK(openBlockLog(t, AccountNumber{"explorer"}, mode)
                .failed("explorer cannot open db blockLog"));
   }
}

// The header reads are for queries: the block log is a node's own record and
// a transaction may not depend on it.
TEST_CASE("a transaction cannot read a header")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice");
   t.finishBlock();
   CHECK(t.from(alice).to<Db>().blockHeader(headNum(t)).failed(
       "subjective databases cannot be read in a deterministic context"));
}

// The one function through which headers are read needs the header of a row
// and nothing behind it.
TEST_CASE("the header of a row is read without its body")
{
   DefaultTestChain t;

   auto alice = t.addAccount("alice");
   t.setAutoBlockStart(false);
   REQUIRE(t.from(alice).to<Nop>().nop().succeeded());
   t.finishBlock();

   auto blockNum = headNum(t);
   auto row      = t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, blockNum));
   REQUIRE(!!row);
   auto stored = storedBlock(t, blockNum);
   REQUIRE(stored.transactions.size() >= 2);
   auto header = psio::to_pssz(stored.header);

   CHECK(blockLogHeaderBytes(*row) == header);

   // Where the header is in the row, found without knowing the layout
   auto at = std::ranges::search(*row, header);
   REQUIRE(!at.empty());
   auto body = static_cast<std::size_t>(at.end() - row->begin());
   REQUIRE(body < row->size());

   // The same row with everything behind the header overwritten
   for (char fill : {'\0', '\xff', '\x5a'})
   {
      auto garbage = *row;
      std::fill(garbage.begin() + body, garbage.end(), fill);
      // (In parentheses, so that the two rows are not printed: ctest runs
      // this with -s, which prints both sides of every comparison, and
      // printing bytes by the hundred thousand ends the run with
      // std::length_error.)
      REQUIRE((garbage != *row));
      CHECK(blockLogHeaderBytes(garbage) == header);
   }
   // ... and with the least a stored block has behind its header: the
   // proof hash and three absent parts
   {
      auto cut = *row;
      cut.resize(body);
      cut.resize(body + 32 + 3, '\0');
      CHECK(blockLogHeaderBytes(cut) == header);
   }
   // With nothing behind it at all it is not a stored block
   {
      auto cut = *row;
      cut.resize(body);
      CHECK(!blockLogHeaderSlice(std::span<const char>{cut}.first(blockLogHeaderPrefix), cut.size())
                 .has_value());
   }
}

// The stored block (doc/consensus/block-sections.md section 11): what the one
// function reads. Checked here against that document's vectors.
namespace
{
   std::vector<char> unhex(std::string_view text)
   {
      std::vector<char> bytes;
      REQUIRE(psio::from_hex(text, bytes));
      return bytes;
   }
}  // namespace

TEST_CASE("the header of a stored block's row")
{
   std::size_t deflated = 0;
   for (const auto& vector : stored_row_vectors::rows)
   {
      INFO(vector.name);
      auto row    = unhex(vector.row);
      auto header = unhex(vector.header);

      CHECK(storedRowHeaderBytes(row) == header);
      // ... found from the row's first five bytes and its length
      CHECK(storedRowHeaderSlice(std::span<const char>{row}.first(storedRowHeaderPrefix),
                                 row.size()) ==
            RowSlice{5, static_cast<std::uint32_t>(header.size())});

      auto stored = readStoredRow(row);
      REQUIRE(stored.has_value());
      // The header is plain, behind the form byte and its length
      CHECK(stored->header.data() == row.data() + 5);
      CHECK(stored->header.size() == header.size());
      // It is a block header
      auto decoded = psio::from_pssz<BlockHeader>(psio::trusted{stored->header});
      CHECK(psio::to_pssz(decoded) == header);

      // The parts' sizes, read without reading the parts
      std::size_t total = 1 + 4 + header.size() + 32;
      for (std::size_t i = 0; i < 3; ++i)
      {
         INFO("part " << i);
         CHECK(stored->parts[i].kind == vector.parts[i].kind);
         CHECK(stored->parts[i].stored == vector.parts[i].stored);
         CHECK(stored->parts[i].size == vector.parts[i].size);
         total += stored->parts[i].stored;
         if (stored->parts[i].kind == 2)
            ++deflated;
      }
      CHECK(total == row.size());

      // What is inside the parts does not matter to the header
      auto garbage = row;
      auto body    = 1 + 4 + header.size() + 32;
      for (std::size_t i = 0, pos = body; i < 3; ++i)
      {
         auto lengths = stored->parts[i].kind == 2 ? 9 : stored->parts[i].kind == 1 ? 5 : 1;
         std::fill(garbage.begin() + pos + lengths, garbage.begin() + pos + stored->parts[i].stored,
                   '\x5a');
         pos += stored->parts[i].stored;
      }
      CHECK(storedRowHeaderBytes(garbage) == header);
   }
   // The vectors have a row with deflated parts
   CHECK(deflated >= 2);
}

TEST_CASE("bytes that are not a stored block")
{
   std::size_t count = 0;
   for (const auto& vector : stored_row_vectors::refused)
   {
      INFO(vector.why);
      auto row = unhex(vector.row);
      CHECK(!readStoredRow(row).has_value());
      ++count;
   }
   CHECK(count == 5);

   // From its first bytes alone: another form (a block's PSSZ among them)
   // and a row too short for a header are refused. (A row cut short later,
   // or with bytes after its last part, is found by reading its parts.)
   for (const auto& vector : stored_row_vectors::refused)
   {
      INFO(vector.why);
      auto row   = unhex(vector.row);
      auto slice = storedRowHeaderSlice(
          std::span<const char>{row}.first(std::min<std::size_t>(row.size(), storedRowHeaderPrefix)),
          row.size());
      if (row.empty() || row[0] != 1)
         CHECK(!slice.has_value());
   }

   // A part of an unknown kind
   auto row = unhex(stored_row_vectors::rows[0].row);
   REQUIRE(readStoredRow(row).has_value());
   auto header = unhex(stored_row_vectors::rows[0].header);
   row[1 + 4 + header.size() + 32] = 3;
   CHECK(!readStoredRow(row).has_value());
}


// Every row of a chain, the blocks of its boot included: the header is where
// the one function says, and a block's id is what the next block names.
TEST_CASE("the header of every block of a chain")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice");
   REQUIRE(t.from(alice).to<Nop>().nop().succeeded());
   t.startBlock();
   t.finishBlock();

   auto     last  = headNum(t);
   BlockNum first = last;
   while (hasBlock(t, first - 1))
      --first;
   REQUIRE(first < last);

   std::size_t                largest = 0;
   std::optional<Checksum256> id;
   for (BlockNum num = first; num <= last; ++num)
   {
      INFO(num);
      auto row = t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
      REQUIRE(!!row);
      largest     = std::max(largest, row->size());
      auto stored = storedBlock(t, num);
      auto header = blockLogHeaderBytes(*row);
      // (In parentheses, not printed: the header of a block that changes
      // the consensus carries the code of the services that verify
      // signatures.)
      CHECK((header == psio::to_pssz(stored.header)));
      // found from the row's first bytes and its length, and nothing else
      auto slice = blockLogHeaderSlice(std::span<const char>{*row}.first(blockLogHeaderPrefix),
                                       row->size());
      REQUIRE(slice.has_value());
      CHECK(slice->size == header.size());
      CHECK(packedHeaderPrevious(header) == stored.header.previous);
      if (id)
         CHECK(packedHeaderPrevious(header) == *id);
      id = BlockInfo{stored.header}.blockId;
   }
   // The boot's blocks are far larger than a service's memory would hold
   // many of
   CHECK(largest > 1024 * 1024);
}
