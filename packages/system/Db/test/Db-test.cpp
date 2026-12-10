#include <services/system/BlockLogRow.hpp>
#include <services/system/Db.hpp>

#include <catch2/catch_test_macros.hpp>
#include <psibase/DefaultTestChain.hpp>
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
   // A row of the block log is a stored block (BlockLogRow.hpp),
   // not a block's PSSZ.
   bool hasBlock(TestChain& t, BlockNum num)
   {
      return !!t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
   }

   // What is read of a stored block here: its header. (Its parts may be
   // deflated, and nothing in this test inflates one.)
   struct StoredBlock
   {
      BlockHeader header;
   };
   StoredBlock storedBlock(TestChain& t, BlockNum num)
   {
      auto row = t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
      REQUIRE(!!row);
      auto read = readStoredRow(*row);
      REQUIRE(read.has_value());
      return {psio::from_pssz<BlockHeader>(psio::trusted{read->header})};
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
   // (The block has transactions: its first part is not empty.)
   REQUIRE(readStoredRow(*row).value().parts[0].size > 0);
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
   // A FOURTH PART: the block's record of failed index events
   // (doc/consensus/header-v2.md, S8). `01 le32(n) bytes` after the
   // proofs part, and nothing else: a row without it is as it was.
   for (const auto& vector : stored_row_vectors::rows)
   {
      auto plain = unhex(vector.row);
      auto read  = readStoredRow(plain);
      REQUIRE(read.has_value());
      CHECK(!read->failedEvents.has_value());

      auto with = plain;
      for (char byte : {'\x01', '\x03', '\x00', '\x00', '\x00', '\x00', '\x02', '\x00'})
         with.push_back(byte);
      auto fourth = readStoredRow(with);
      REQUIRE(fourth.has_value());
      REQUIRE(fourth->failedEvents.has_value());
      CHECK(fourth->failedEvents->kind == 1);
      CHECK(fourth->failedEvents->size == 3);
      CHECK(fourth->failedEvents->stored == 8);
      CHECK(fourth->parts == read->parts);
      CHECK(fourth->header.size() == read->header.size());
      // The header is read from where it was.
      CHECK(storedRowHeaderBytes(with) == unhex(vector.header));

      // Not a form of the fourth part: 00, 02; a length that is not the
      // rest of the row; a byte after it.
      for (char kind : {'\x00', '\x02', '\x03'})
      {
         auto other                = with;
         other[plain.size()]       = kind;
         CHECK(!readStoredRow(other).has_value());
      }
      auto shorter = with;
      shorter.pop_back();
      CHECK(!readStoredRow(shorter).has_value());
      auto longer = with;
      longer.push_back('\x00');
      CHECK(!readStoredRow(longer).has_value());
   }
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


// THE RULE OF `open` FOR A SERVICE'S OWN ROWS, line by line as the node
// applies it on an index thread: the 25 vectors of
// rust/node/psinode-native/tests/data/standard-open-vectors.txt, copied
// here (caller, prefix in hex, mode, allowed). A change there is a change
// here.
//
// And the same lines for the events databases 17 to 19
// (gofractally/psibase#2405), which `db` gives READ ONLY under the same
// prefix rule: a line that reads is as the vector says, every line that
// writes is refused.
namespace
{
   struct OpenVector
   {
      std::uint64_t caller;
      const char*   prefix;
      std::uint8_t  mode;
      bool          allowed;
   };
   constexpr std::uint64_t aliceNum = 351191174077921280ull;
   constexpr std::uint64_t nearNum  = 351191174077921281ull;
   const OpenVector        openVectors[] = {
       {aliceNum, "04DFAE831B2AB800", 3, true},      {aliceNum, "04DFAE831B2AB800", 2, true},
       {aliceNum, "04DFAE831B2AB800", 1, true},      {aliceNum, "04DFAE831B2AB8000001", 3, true},
       {aliceNum, "04DFAE831B2AB8000001", 1, true},  {aliceNum, "", 3, false},
       {aliceNum, "", 2, false},                     {aliceNum, "", 1, false},
       {aliceNum, "04DFAE831B2AB8", 1, true},        {aliceNum, "04DFAE831B2AB8", 2, false},
       {aliceNum, "04DFAE831B2AB8", 3, false},       {aliceNum, "04DFAE831B2A", 1, false},
       {aliceNum, "04DFAE831B2AB801", 1, true},      {aliceNum, "04DFAE831B2AB80100", 1, true},
       {aliceNum, "04DFAE831B2AB801", 2, false},     {aliceNum, "04DFAE831B2AB80100", 3, false},
       {aliceNum, "055E340B1BA42900", 1, false},     {aliceNum, "055E340B1BA42900", 2, false},
       {aliceNum, "055E340B1BA42900", 3, false},     {nearNum, "04DFAE831B2AB800", 1, true},
       {nearNum, "04DFAE831B2AB800", 2, false},      {nearNum, "04DFAE831B2AB800", 3, false},
       {nearNum, "04DFAE831B2AB801", 3, true},       {aliceNum, "04DFAE831B2AB800", 0, false},
       {aliceNum, "04DFAE831B2AB800", 4, false},
   };

   // The two callers: alice, and the account whose number differs from
   // hers in the last byte, `alice+1`, which only alice makes.
   void addCallers(DefaultTestChain& t)
   {
      t.addAccount(AccountNumber{aliceNum});
      REQUIRE(AccountNumber{nearNum}.str() == "alice+1");
      Action act{.sender  = AccountNumber{aliceNum},
                 .service = AccountNumber{"accounts"},
                 .method  = MethodNumber{"newAccount"},
                 .rawData = psio::to_pssz(std::tuple{AccountNumber{nearNum}, AccountNumber{"auth-any"},
                                                     std::uint8_t{2}})};
      REQUIRE(!t.pushTransaction(t.makeTransaction({std::move(act)})).error);
   }

   // What `db` itself says when it refuses; anything else is the node's.
   bool refusedByDb(const TransactionTrace& trace)
   {
      if (!trace.error)
         return false;
      return trace.error->find("another service's prefix") != std::string::npos ||
             trace.error->find(" cannot write db ") != std::string::npos ||
             trace.error->find(" cannot open db ") != std::string::npos;
   }

   TransactionTrace openAs(TestChain& t, std::uint64_t caller, std::uint32_t db, const OpenVector& v)
   {
      Action act{.sender  = AccountNumber{caller},
                 .service = Db::service,
                 .method  = MethodNumber{"open"},
                 .rawData = psio::to_pssz(std::tuple{db, unhex(v.prefix), v.mode})};
      return t.pushTransaction(t.makeTransaction({std::move(act)}));
   }
}  // namespace

TEST_CASE("open follows the node's vectors for a service's own rows")
{
   DefaultTestChain t;
   REQUIRE(AccountNumber{"alice"}.value == aliceNum);
   addCallers(t);
   REQUIRE(std::size(openVectors) == 25);
   int line = 0;
   for (const auto& v : openVectors)
   {
      ++line;
      auto trace = openAs(t, v.caller, static_cast<std::uint32_t>(DbId::service), v);
      INFO("vector " << line << ": prefix " << v.prefix << " mode " << int(v.mode) << ": "
                     << trace.error.value_or("allowed"));
      CHECK(!trace.error == v.allowed);
      // Modes 0 and 4 pass the prefix rule and are refused by the node.
      if (v.mode == 0 || v.mode == 4)
         CHECK(!refusedByDb(trace));
      else if (!v.allowed)
         CHECK(refusedByDb(trace));
   }
}

TEST_CASE("the events databases are opened read only, under the same prefix rule")
{
   DefaultTestChain t;
   addCallers(t);
   for (std::uint32_t db : {17u, 18u, 19u})
   {
      int line = 0;
      for (const auto& v : openVectors)
      {
         ++line;
         auto trace = openAs(t, v.caller, db, v);
         INFO("database " << db << ", vector " << line << ": prefix " << v.prefix << " mode "
                          << int(v.mode) << ": " << trace.error.value_or("allowed"));
         bool writes   = v.mode == 2 || v.mode == 3;
         bool readable = std::string_view{v.prefix}.starts_with("04DFAE831B2AB8");
         if (writes)
         {
            // Nobody writes an events database through `db`.
            REQUIRE(!!trace.error);
            CHECK(trace.error->find(" cannot write db ") != std::string::npos);
         }
         else if (!readable)
         {
            REQUIRE(!!trace.error);
            CHECK(trace.error->find("another service's prefix") != std::string::npos);
         }
         else
         {
            // `db` lets it through. What the node then does with the
            // number is the node's: a node without index threads does
            // not know the database.
            CHECK(!refusedByDb(trace));
         }
      }
   }
   // A privileged service does not write one through `db` either.
   OpenVector own{Db::service.value, "", 3, false};
   auto       trace = openAs(t, AccountNumber{"transact"}.value, 17, own);
   REQUIRE(!!trace.error);
   CHECK(trace.error->find(" cannot write db ") != std::string::npos);
}

// THE INDEX CONFIGURATION ROW (native table 24, key 00 18 00;
// gofractally/psibase#2405) is read by any service through the rule
// `open` has for the native database: anybody reads it, and only a
// privileged service writes it.
TEST_CASE("any service opens the native database to read, the index configuration row too")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice");
   OpenVector       read{alice.value, "001800", 1, true};
   OpenVector       write{alice.value, "001800", 2, false};
   OpenVector       both{alice.value, "001800", 3, false};
   auto             native = static_cast<std::uint32_t>(DbId::native);
   CHECK(!openAs(t, alice.value, native, read).error);
   for (const auto& v : {write, both})
   {
      auto trace = openAs(t, alice.value, native, v);
      REQUIRE(!!trace.error);
      CHECK(trace.error->find("alice cannot write db native") != std::string::npos);
   }
}
