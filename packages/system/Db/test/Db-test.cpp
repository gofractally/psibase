#include <services/system/BlockLogRow.hpp>
#include <services/system/Db.hpp>

#include <catch2/catch_test_macros.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/testerApi.hpp>
#include <psio/to_hex.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/SetCode.hpp>
#include <services/test/IndexRead.hpp>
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

   // (The sizes first and the bytes in parentheses, here and below: ctest
   // runs this with -s, which prints both sides of every comparison, and a
   // comparison of byte vectors that ends in std::length_error while it is
   // printed says nothing about what differed.)
   {
      auto got = blockLogHeaderBytes(*row);
      CHECK(got.size() == header.size());
      CHECK((got == header));
   }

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
      auto got = blockLogHeaderBytes(garbage);
      CHECK(got.size() == header.size());
      CHECK((got == header));
   }
   // ... and with the least a stored block has behind its header: the
   // proof hash and three absent parts
   {
      auto cut = *row;
      cut.resize(body);
      cut.resize(body + 32 + 3, '\0');
      auto got = blockLogHeaderBytes(cut);
      CHECK(got.size() == header.size());
      CHECK((got == header));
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

      // A FIFTH PART: the commits to delta sets the block includes
      // (doc/consensus/delta-set-attestation.md, section 9). After the
      // record of failed events, or after `00` where the block has none.
      // (A list of one commit, as the node packs it.)
      const auto        one = unhex(stored_row_vectors::oneCommit);
      std::vector<char> commits{'\x01'};
      for (int i = 0; i < 4; ++i)
         commits.push_back(static_cast<char>((one.size() >> (8 * i)) & 0xff));
      commits.insert(commits.end(), one.begin(), one.end());
      auto                    both = with;
      both.insert(both.end(), commits.begin(), commits.end());
      auto fifth = readStoredRow(both);
      REQUIRE(fifth.has_value());
      REQUIRE(fifth->failedEvents.has_value());
      REQUIRE(fifth->deltaCommits.has_value());
      CHECK(fifth->failedEvents->size == 3);
      CHECK(fifth->deltaCommits->kind == 1);
      CHECK(fifth->deltaCommits->size == one.size());
      CHECK(fifth->deltaCommits->stored == one.size() + 5);
      CHECK(fifth->parts == read->parts);
      CHECK(storedRowHeaderBytes(both) == unhex(vector.header));
      // No record of failed events, and commits: `00` holds its place.
      auto only = plain;
      only.push_back('\x00');
      // A row does not end with that `00`.
      CHECK(!readStoredRow(only).has_value());
      only.insert(only.end(), commits.begin(), commits.end());
      auto alone = readStoredRow(only);
      REQUIRE(alone.has_value());
      CHECK(!alone->failedEvents.has_value());
      REQUIRE(alone->deltaCommits.has_value());
      CHECK(alone->deltaCommits->size == one.size());
      // Not the commits part: another first byte, the empty list, a
      // length that is not the rest of the row, a byte after it.
      for (char kind : {'\x00', '\x02', '\x03'})
      {
         auto other         = both;
         other[with.size()] = kind;
         CHECK(!readStoredRow(other).has_value());
      }
      auto empty = with;
      for (char byte : {'\x01', '\x00', '\x00', '\x00', '\x00'})
         empty.push_back(byte);
      CHECK(!readStoredRow(empty).has_value());
      // The empty list as PSSZ writes one: a table of no length.
      auto none = with;
      for (char byte : {'\x01', '\x04', '\x00', '\x00', '\x00', '\x00', '\x00', '\x00', '\x00'})
         none.push_back(byte);
      CHECK(!readStoredRow(none).has_value());
      auto cut = both;
      cut.pop_back();
      CHECK(!readStoredRow(cut).has_value());
      auto more = both;
      more.push_back('\x00');
      CHECK(!readStoredRow(more).has_value());
   }

   // THE NODE'S OWN ROWS with these parts
   // (doc/consensus/vectors/delta-attest.json: blocks[].stored, notStored).
   for (const auto& vector : stored_row_vectors::withCommits)
   {
      auto row  = unhex(vector.row);
      auto read = readStoredRow(row);
      REQUIRE(read.has_value());
      CHECK(read->failedEvents.has_value() == (vector.failedEvents >= 0));
      CHECK(read->deltaCommits.has_value() == (vector.deltaCommits >= 0));
      if (read->failedEvents)
         CHECK(static_cast<int>(read->failedEvents->size) == vector.failedEvents);
      if (read->deltaCommits)
         CHECK(static_cast<int>(read->deltaCommits->size) == vector.deltaCommits);
      // The header is the first thing of the row, as in any row.
      CHECK(storedRowHeaderBytes(row).size() == read->header.size());
   }
   for (const auto& row : stored_row_vectors::notWithCommits)
      CHECK(!readStoredRow(unhex(row)).has_value());
   // Commits that are not exactly a packing (a place after a commit's last
   // member): the node refuses the row, and so does this reader.
   for (const auto& row : stored_row_vectors::notExact)
      CHECK(!readStoredRow(unhex(row)).has_value());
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

// AN INDEX THREAD'S DATABASE, FROM OUTSIDE THE THREAD (gofractally/psibase#2405)
//
// What an app's index service keeps in its thread's database (events1 to
// events3, DbId 17 to 19) is what the app's queries answer from. `open` gives
// those databases read only, and by the read rule of the service database:
// the prefix must begin with the first 7 of the 8 bytes of the caller's
// account as a key. The 8th byte is the sub-account, so a caller reads the
// rows of its own account and of the other sub-accounts of the same primary
// account, and nothing else.

namespace
{
   using TestService::IndexRead;
   using Bytes = std::vector<char>;

   Bytes bytes(std::string_view text)
   {
      return {text.begin(), text.end()};
   }

   // The 8 bytes of an account as a key
   Bytes keyOf(AccountNumber account)
   {
      return psio::encode(psio::key{}, account);
   }

   Bytes firstBytes(Bytes key, std::size_t n)
   {
      key.resize(n);
      return key;
   }

   // Why the transaction failed, all of it; empty if it did not fail
   std::string errorOf(TraceResult result)
   {
      return result.trace().error.value_or("");
   }
   // The refusal a caller of `db` is given: db's words as they are (no
   // node puts the service's name before them)
   std::string refused(std::string text)
   {
      return text;
   }
   // A row as text, to be printed when it is not the one expected
   std::string text(const std::optional<Bytes>& row)
   {
      return row ? std::string{row->begin(), row->end()} : "<no row>";
   }
   const std::string allowed;

   // IndexRead under `account`. A sub-account is made by its primary account.
   void addReader(DefaultTestChain& t, AccountNumber account)
   {
      auto creator = account.subaccount() ? account.base() : Accounts::service;
      REQUIRE(t.from(creator)
                  .to<Accounts>()
                  .newAccount(account, AuthAny::service, NewAccountMode::requireNew)
                  .succeeded());
      const auto stated = notCompressed(readWholeFile("IndexRead.wasm"));
      REQUIRE(t.from(account.base())
                  .to<SetCode>()
                  .setCode(account, 0, 0, stated.inflatedSize, stated.code)
                  .succeeded());
   }

   // The copy of IndexRead at `account`, called by the account itself
   auto reader(TestChain& t, AccountNumber account)
   {
      return TestChain::ServiceUser<IndexRead>(t, account, account, KeyList{});
   }

   // The service at `account` asks `db` for `events` under `prefix`
   auto openAs(DefaultTestChain& t,
               AccountNumber     account,
               DbId              events,
               const Bytes&      prefix,
               KvMode            mode = KvMode::read)
   {
      return errorOf(reader(t, account).open(events, prefix, mode));
   }

   struct IndexChain
   {
      DefaultTestChain t;
      // An app: its primary account, its query service and its index service
      AccountNumber app{"idxapp"};
      AccountNumber query{"idxapp+1"};
      AccountNumber index{"idxapp+2"};
      // Another app's query service
      AccountNumber otherApp{"othapp"};
      AccountNumber other{"othapp+1"};
      // An account whose name begins with the app's
      AccountNumber alike{"idxappx"};

      static constexpr DbId dbs[] = {DbId::events1, DbId::events2, DbId::events3};

      Bytes rowValue(DbId db) const { return bytes("kept in " + to_string(db)); }

      IndexChain()
      {
         // What the rule rests on: the accounts of one app differ in the
         // last byte of their key and in nothing else.
         REQUIRE(firstBytes(keyOf(query), 7) == firstBytes(keyOf(app), 7));
         REQUIRE(firstBytes(keyOf(index), 7) == firstBytes(keyOf(app), 7));
         REQUIRE(firstBytes(keyOf(other), 7) != firstBytes(keyOf(app), 7));
         REQUIRE(firstBytes(keyOf(alike), 7) != firstBytes(keyOf(app), 7));

         for (auto account : {app, query, otherApp, other, alike})
            addReader(t, account);

         // A row under the index service's account in each of the three
         // databases. Only an index thread writes there in a block; a test
         // puts the row between blocks and commits the state, the way the
         // loader of a snapshot does.
         t.finishBlock();
         for (auto db : dbs)
         {
            auto key   = keyOf(index);
            auto rest  = bytes("row");
            auto value = rowValue(db);
            key.insert(key.end(), rest.begin(), rest.end());
            tester::raw::putEventsRow(t.nativeHandle(), db, key.data(), key.size(), value.data(),
                                      value.size());
         }
         tester::raw::commitState(t.nativeHandle());
         for (auto db : dbs)
         {
            auto key = keyOf(index);
            key.insert(key.end(), {'r', 'o', 'w'});
            REQUIRE(text(t.kvGetRaw(db, key)) == text(rowValue(db)));
         }
      }

      // The service at `account` opens `db` under `prefix` and reads the
      // row at `prefix` + `key`: the row as text, or why it was refused
      std::string read(AccountNumber account, DbId db, const Bytes& prefix, const Bytes& key)
      {
         auto result = reader(t, account).read(db, prefix, key);
         if (auto& error = result.trace().error)
            return *error;
         return text(result.returnVal());
      }
   };
}  // namespace

TEST_CASE("an app's services read what its index service keeps in an index thread's database")
{
   IndexChain c;
   for (auto db : IndexChain::dbs)
   {
      INFO(to_string(db));
      auto row = text(c.rowValue(db));
      // (a) the query service, a sibling sub-account of the index service
      CHECK(c.read(c.query, db, keyOf(c.index), bytes("row")) == row);
      // (b) the primary account
      CHECK(c.read(c.app, db, keyOf(c.index), bytes("row")) == row);
      // A caller's own account
      CHECK(openAs(c.t, c.query, db, keyOf(c.query)) == allowed);
      CHECK(openAs(c.t, c.app, db, keyOf(c.app)) == allowed);
      // The 7 bytes all the app's accounts share: the least a prefix may be
      {
         auto rest = keyOf(c.index);
         rest.erase(rest.begin(), rest.begin() + 7);
         rest.insert(rest.end(), {'r', 'o', 'w'});
         CHECK(c.read(c.query, db, firstBytes(keyOf(c.app), 7), rest) == row);
      }
   }
}

TEST_CASE("an index thread's database is given to no other app")
{
   IndexChain c;
   for (auto db : IndexChain::dbs)
   {
      INFO(to_string(db));
      // (c) another app's service asks for the app's rows
      CHECK(openAs(c.t, c.other, db, keyOf(c.index)) ==
            refused("othapp+1 cannot read from another service's prefix: idxapp+2"));
      CHECK(openAs(c.t, c.other, db, keyOf(c.app)) ==
            refused("othapp+1 cannot read from another service's prefix: idxapp"));
      CHECK(openAs(c.t, c.otherApp, db, keyOf(c.index)) ==
            refused("othapp cannot read from another service's prefix: idxapp+2"));
      // (d) an account whose name merely begins with the app's
      CHECK(openAs(c.t, c.alike, db, keyOf(c.index)) ==
            refused("idxappx cannot read from another service's prefix: idxapp+2"));
      CHECK(openAs(c.t, c.query, db, keyOf(c.alike)) ==
            refused("idxapp+1 cannot read from another service's prefix: idxappx"));
      // (d) a prefix that holds more than the caller's app: the whole
      // database, and every length short of the 7 bytes
      for (std::size_t n = 0; n < 7; ++n)
      {
         INFO(n);
         CHECK(openAs(c.t, c.query, db, firstBytes(keyOf(c.query), n)) ==
               refused("idxapp+1 cannot read from another service's prefix"));
      }
   }
}

TEST_CASE("no service writes an index thread's database")
{
   IndexChain c;
   for (auto db : IndexChain::dbs)
   {
      INFO(to_string(db));
      for (auto mode : {KvMode::write, KvMode::readWrite})
      {
         // (e) its own prefix included
         CHECK(openAs(c.t, c.query, db, keyOf(c.query), mode) ==
               refused("idxapp+1 cannot write db " + to_string(db)));
         CHECK(openAs(c.t, c.app, db, keyOf(c.app), mode) ==
               refused("idxapp cannot write db " + to_string(db)));
         CHECK(openAs(c.t, c.query, db, keyOf(c.index), mode) ==
               refused("idxapp+1 cannot write db " + to_string(db)));
         CHECK(openAs(c.t, c.other, db, keyOf(c.index), mode) ==
               refused("othapp+1 cannot write db " + to_string(db)));
         CHECK(openAs(c.t, c.query, db, {}, mode) ==
               refused("idxapp+1 cannot write db " + to_string(db)));
      }
   }
}

// (f) The rule of the service database, which the rule above is taken from,
// is what it was.
TEST_CASE("the service database: read by the app, written by the account")
{
   IndexChain c;
   CHECK(openAs(c.t, c.query, DbId::service, keyOf(c.query), KvMode::readWrite) == allowed);
   CHECK(openAs(c.t, c.query, DbId::service, keyOf(c.app)) == allowed);
   CHECK(openAs(c.t, c.query, DbId::service, keyOf(c.app), KvMode::write) ==
         refused("idxapp+1 cannot write to another service's prefix: idxapp"));
   CHECK(openAs(c.t, c.other, DbId::service, keyOf(c.app)) ==
         refused("othapp+1 cannot read from another service's prefix: idxapp"));
   CHECK(openAs(c.t, c.query, DbId::service, {}) ==
         refused("idxapp+1 cannot read from another service's prefix"));
}
