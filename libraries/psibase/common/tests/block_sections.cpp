// A block's body in three sections and its hashes
// (doc/consensus/block-sections.md, sections 1, 2, 3 and 9): the `blocks`
// of doc/consensus/vectors/block-sections.json, which the Rust node makes
// and reads. And the section of failed events
// (doc/consensus/header-v2.md, section 10): `failedEvents` of the same
// file.
//
// Built for wasm too (psibase-common-tests under the build's tester). There
// a refusal ends the program instead of throwing, so the lines that expect
// one are the native build's alone (#ifndef COMPILING_WASM).

#include "tree_by_hand.hpp"

#include <psibase/block.hpp>
#include <psibase/blockStore.hpp>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>
#include <fstream>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>
#include <rapidjson/document.h>
#include <string>
#include <vector>

using namespace psibase;

namespace
{
   rapidjson::Document loadVectors()
   {
      std::ifstream in{PSIBASE_BLOCK_SECTIONS_VECTORS, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }

   std::vector<char> unhex(const rapidjson::Value& v)
   {
      std::string_view text{v.GetString(), v.GetStringLength()};
      auto             nibble = [](char ch) -> unsigned
      { return ch <= '9' ? ch - '0' : (ch | 0x20) - 'a' + 10; };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(nibble(text[i]) * 16 + nibble(text[i + 1])));
      return result;
   }

   Checksum256 checksum(const rapidjson::Value& v)
   {
      auto        bytes = unhex(v);
      Checksum256 result;
      REQUIRE(bytes.size() == result.size());
      std::memcpy(result.data(), bytes.data(), result.size());
      return result;
   }

   // A Block with one member more than this code knows: what a later
   // version of the format could send. A reader takes it and does not
   // see the member.
   struct BlockAndMore
   {
      BlockHeader                                                header;
      std::vector<psio::shared_pssz<Transaction>>                transactions;
      std::vector<std::vector<std::vector<char>>>                subjectiveData;
      Checksum256                                                proofHash = {};
      std::optional<std::vector<std::vector<std::vector<char>>>> proofs;
      std::optional<std::vector<char>>                           failedEvents;
      std::optional<std::vector<DeltaCommit>>                    deltaCommits;
      std::optional<std::vector<char>>                           more;
      PSIO_REFLECT(BlockAndMore,
                   header,
                   transactions,
                   subjectiveData,
                   proofHash,
                   proofs,
                   failedEvents,
                   deltaCommits,
                   more)
   };

   // A commit to a delta set with a place after `proof` that no node
   // knows.
   struct CommitOfLater
   {
      AccountNumber                producer;
      BlockNum                     through = 0;
      Checksum256                  commit  = {};
      std::vector<char>            proof;
      std::optional<std::uint32_t> later;
      PSIO_REFLECT(CommitOfLater, producer, through, commit, proof, later)
   };

   std::vector<std::vector<char>> list(const rapidjson::Value& v)
   {
      std::vector<std::vector<char>> result;
      for (const auto& item : v.GetArray())
         result.push_back(unhex(item));
      return result;
   }

   void putLe32(std::vector<char>& out, std::size_t n)
   {
      for (int i = 0; i < 4; ++i)
         out.push_back(static_cast<char>(n >> (8 * i)));
   }
}  // namespace

namespace
{
   // `executionRoot` of a case: no bytes, a leaf (32) or a node (16)
   TreeHash rootOf(const rapidjson::Value& c)
   {
      return tree_by_hand::treeHash(unhex(c["executionRoot"]));
   }
   // `leaves` of a case: the leaves of its tree, in order
   std::vector<Checksum256> leavesOf(const rapidjson::Value& c)
   {
      std::vector<Checksum256> result;
      for (const auto& leaf : c["leaves"].GetArray())
         result.push_back(checksum(leaf));
      return result;
   }
}  // namespace

TEST_CASE("block sections: the vectors", "[block][block-sections]")
{
   auto        doc    = loadVectors();
   const auto& blocks = doc["blocks"];
   REQUIRE(blocks.IsArray());
   REQUIRE(blocks.Size() == 4);
   for (const auto& c : blocks.GetArray())
   {
      std::string name{c["name"].GetString()};
      INFO("block: " << name);
      const auto packed  = unhex(c["block"]);
      const auto without = unhex(c["blockWithoutProofs"]);

      // The hashes, fed a transaction at a time from what the case
      // lists, under the header's `previous`
      const auto previous =
          psio::from_pssz<BlockHeader>(std::span<const char>{unhex(c["header"])}).previous;
      BlockHashes              hashes{previous};
      std::vector<Checksum256> leaves;
      for (const auto& t : c["transactions"].GetArray())
      {
         auto trx = unhex(t["transaction"]);
         CHECK(sha256(trx.data(), trx.size()) == checksum(t["id"]));
         hashes.pushTransaction(trx, list(t["subjectiveData"]));
         hashes.pushProofs(list(t["proofs"]));
         leaves.push_back(
             tree_by_hand::transactionLeaf(checksum(t["id"]), list(t["subjectiveData"])));
      }
      CHECK(hashes.executionRoot() == rootOf(c));
      CHECK(hashes.proofHash() == checksum(c["proofHash"]));
      CHECK(hashes.trxHash() == checksum(c["trxHash"]));
      {
         // The file's leaves and its root are the rule's, made by hand
         CHECK(leaves == leavesOf(c));
         CHECK(tree_by_hand::rootBytes(previous, leaves) == unhex(c["executionRoot"]));
         CHECK(tree_by_hand::trxHash(unhex(c["executionRoot"]), checksum(c["proofHash"])) ==
               checksum(c["trxHash"]));
         auto pre = unhex(c["proofPreimage"]);
         CHECK(sha256(pre.data(), pre.size()) == checksum(c["proofHash"]));
      }

      // The block: its bytes, its sections, the same hashes from them
      REQUIRE(psio::validate_pssz<Block>(std::span<const char>{packed}).ok());
      auto block = psio::from_pssz<Block>(std::span<const char>{packed});
      CHECK(psio::to_pssz(block) == packed);
      CHECK(psio::to_pssz(block.header) == unhex(c["header"]));
      CHECK(BlockInfo{block.header}.blockId == checksum(c["blockId"]));
      REQUIRE(block.proofs.has_value());
      const auto n = c["transactions"].Size();
      CHECK(block.transactions.size() == n);
      CHECK(block.subjectiveData.size() == n);
      CHECK(block.proofs->size() == n);
      CHECK(block.header.trxHash == checksum(c["trxHash"]));
      CHECK(block.proofHash == checksum(c["proofHash"]));
      CHECK(block.executionRoot() == rootOf(c));
      CHECK(Block::proofHashOf(*block.proofs) == checksum(c["proofHash"]));
      CHECK(block.bodyMatchesHeader());
      for (std::size_t i = 0; i < n; ++i)
      {
         const auto& t   = c["transactions"][static_cast<rapidjson::SizeType>(i)];
         auto        trx = block.signedTransaction(i);
         CHECK(std::vector<char>(trx.transaction.data(),
                                 trx.transaction.data() + trx.transaction.size()) ==
               unhex(t["transaction"]));
         CHECK(trx.subjectiveData == list(t["subjectiveData"]));
         CHECK(trx.proofs == list(t["proofs"]));
      }

      // What the producer signs
      {
         BlockSignatureInfo    info{BlockInfo{block.header}};
         std::span<const char> bytes = info;
         CHECK(std::vector<char>(bytes.begin(), bytes.end()) == unhex(c["signedBytes"]));
      }

      // Without its proofs section it is the same block: header, id, the
      // other two sections; the member proofHash stands for the section
      auto bare = block;
      bare.proofs.reset();
      CHECK(psio::to_pssz(bare) == without);
      CHECK(bare.bodyMatchesHeader());
      auto read = psio::from_pssz<Block>(std::span<const char>{without});
      CHECK(!read.proofs.has_value());
      CHECK(read.proofHash == block.proofHash);

      // Signed
      SignedBlock signedBlock{.block = block, .signature = unhex(c["signature"])};
      CHECK(psio::to_pssz(signedBlock) == unhex(c["signedBlock"]));
      signedBlock.block = bare;
      CHECK(psio::to_pssz(signedBlock) == unhex(c["signedBlockWithoutProofs"]));

      // R7: a body that is not the header's is refused, whichever part
      // differs, with the same header and id
      if (n)
      {
         auto altered = block;
         altered.subjectiveData[0].push_back({});
         CHECK(!altered.bodyMatchesHeader());
         altered = block;
         (*altered.proofs)[0].push_back({'x'});
         CHECK(!altered.bodyMatchesHeader());
         altered = block;
         altered.proofs->pop_back();
         CHECK(!altered.bodyMatchesHeader());
         altered = block;
         altered.subjectiveData.pop_back();
         CHECK(!altered.bodyMatchesHeader());
         altered = block;
         altered.transactions.pop_back();
         CHECK(!altered.bodyMatchesHeader());
      }
      auto altered = block;
      altered.proofHash[0] ^= 1;
      CHECK(!altered.bodyMatchesHeader());
      altered = bare;
      altered.proofHash[0] ^= 1;
      CHECK(!altered.bodyMatchesHeader());
   }
}

// The stored block (section 11, S1 to S5)
TEST_CASE("block sections: the stored block", "[block][block-sections][stored]")
{
   using Catch::Matchers::StartsWith;
   auto doc = loadVectors();
   auto same = [](const Block& a, const Block& b) { return psio::to_pssz(a) == psio::to_pssz(b); };

   for (const auto& c : doc["blocks"].GetArray())
   {
      INFO("block: " << c["name"].GetString());
      const auto packed  = unhex(c["block"]);
      const auto plain   = unhex(c["storedPlain"]);
      const auto without = unhex(c["storedPlainWithoutProofs"]);
      auto       block   = psio::from_pssz<Block>(std::span<const char>{packed});
      auto       bare    = block;
      bare.proofs.reset();

      // A writer that compresses nothing writes exactly these bytes
      CHECK(toStored(block, std::nullopt) == plain);
      CHECK(toStored(bare, std::nullopt) == without);
      // and so does the row made of the block's bytes as they came: byte
      // for byte the Rust node's row (its stored_from_packed)
      CHECK(storedFromPacked(packed, std::nullopt) == plain);
      CHECK(storedFromPacked(unhex(c["blockWithoutProofs"]), std::nullopt) == without);
      CHECK(storedWithoutProofs(plain) == without);
      CHECK(storedWithoutProofs(without) == without);
      // and any reader gets the block back, and the header from byte 5 on
      CHECK(psio::to_pssz(fromStored(plain)) == packed);
      CHECK(psio::to_pssz(fromStored(without)) == unhex(c["blockWithoutProofs"]));
      auto header = storedHeaderBytes(plain);
      CHECK(header.data() == plain.data() + 5);
      CHECK(std::vector<char>(header.begin(), header.end()) == unhex(c["header"]));
      CHECK(psio::to_pssz(storedHeader(without)) == unhex(c["header"]));
      auto parts = storedParts(plain);
      CHECK(parts[0].kind == storedPartPlain);
      CHECK(parts[1].kind == storedPartPlain);
      CHECK(parts[2].kind == storedPartPlain);
      CHECK(storedParts(without)[2] == StoredPart{});
      // This library's own choice, whatever it is, reads back the same
      CHECK(same(fromStored(toStored(block)), block));
      CHECK(same(fromStored(toStored(block, 9)), block));
      CHECK(same(fromStored(toStored(bare)), bare));
   }

   // A block whose parts deflate
   {
      const auto& c        = doc["stored"];
      const auto  packed   = unhex(c["block"]);
      const auto  row      = unhex(c["row"]);
      const auto  rowPlain = unhex(c["rowPlain"]);
      auto        block    = psio::from_pssz<Block>(std::span<const char>{packed});
      // The Rust library's row: 02, 02, 01
      auto parts = storedParts(row);
      CHECK(parts[0].kind == storedPartDeflate);
      CHECK(parts[1].kind == storedPartDeflate);
      CHECK(parts[2].kind == storedPartPlain);
      CHECK(psio::to_pssz(fromStored(row)) == packed);
      CHECK(psio::to_pssz(fromStored(rowPlain)) == packed);
      CHECK(toStored(block, std::nullopt) == rowPlain);
      CHECK(storedFromPacked(packed, std::nullopt) == rowPlain);
      auto plainParts = storedParts(rowPlain);
      for (int i = 0; i < 3; ++i)
         CHECK(plainParts[i].size == parts[i].size);
      CHECK(fromStoredWithin(row, parts[0].size + parts[1].size + parts[2].size).header.blockNum ==
            block.header.blockNum);
#ifndef COMPILING_WASM
      CHECK_THROWS_WITH(
          fromStoredWithin(row, parts[0].size + parts[1].size + parts[2].size - 1),
          StartsWith("block log row is not a stored block: its parts say they are longer"));
#endif

      // This library's row need not be the same bytes (S4); it is shorter
      // than the plain one and reads back the same, from either start
      auto mine = toStored(block);
      CHECK(mine.size() < rowPlain.size());
      CHECK(storedParts(mine)[0].kind == storedPartDeflate);
      CHECK(storedParts(mine)[2].kind == storedPartPlain);
      CHECK(psio::to_pssz(fromStored(mine)) == packed);
      auto later = compressStored(rowPlain);
      REQUIRE(later.has_value());
      CHECK(*later == mine);
      CHECK(!compressStored(mine).has_value());
      CHECK(!compressStored(row).has_value());
      auto headerOfRow = storedHeaderBytes(row);
      CHECK(headerOfRow.data() == row.data() + 5);

#ifndef COMPILING_WASM
      // S5: a deflated part that is not exactly what it says
      std::size_t at = 5 + headerOfRow.size() + 32;
      REQUIRE(row[at] == 2);
      auto wrong = row;
      wrong[at + 1] ^= 1;  // n: one byte more or fewer than the stream holds
      CHECK_THROWS_WITH(fromStored(wrong),
                        StartsWith("block log row is not a stored block: a part does not"));
      wrong = row;
      wrong[at] = 3;
      CHECK_THROWS_WITH(fromStored(wrong),
                        StartsWith("block log row is not a stored block: a part of an unknown kind"));
      // the three sections differ in length
      auto shorter = block;
      shorter.subjectiveData.pop_back();
      CHECK_THROWS_WITH(fromStored(toStored(shorter)),
                        StartsWith("block log row is not a stored block: its parts differ"));
      // no transactions part
      wrong = std::vector<char>(row.begin(), row.begin() + at);
      wrong.push_back(0);
      wrong.insert(wrong.end(), rowPlain.end() - 1, rowPlain.end());
      CHECK_THROWS_WITH(fromStored(wrong), StartsWith("block log row is not a stored block: "));
#endif
   }

   // Rows a reader refuses
   const auto& refused = doc["notStored"];
   REQUIRE(refused.Size() == 5);
#ifndef COMPILING_WASM
   for (const auto& c : refused.GetArray())
   {
      INFO("not stored: " << c["why"].GetString());
      const auto row = unhex(c["row"]);
      CHECK_THROWS_WITH(fromStored(row), StartsWith("block log row is not a stored block: "));
      CHECK_THROWS_WITH(storedParts(row), StartsWith("block log row is not a stored block: "));
   }
#endif
}

// The record of failed events is a section of the block
// (doc/consensus/header-v2.md, section 10: M2, M3 and M4), from the
// file's bytes alone: the hash covers it after the last transaction, and
// every form of the block carries it, with or without the proofs.
// A member's bytes inside a packed block are the member's own packing. So a
// reader that does not unpack a block (a view of it) can copy a member's
// bytes into the block's stored row, or hash them, and gets what toStored
// and the hashes make from the unpacked members. For an optional member it
// is the bytes of the value in it: the member's own bytes may begin with a
// byte that says it is there.
TEST_CASE("block sections: a member's bytes in a packed block are the member's own packing",
          "[block][block-sections][views]")
{
   auto doc   = loadVectors();
   auto bytes = [](const auto& view)
   {
      auto b = psio::bytes(view);
      return std::vector<char>(b.begin(), b.end());
   };
   std::size_t withProofs = 0, withTransactions = 0, withFailedEvents = 0, withCommits = 0;
   auto        check = [&](const std::vector<char>& packed)
   {
      auto                   block = psio::from_pssz<Block>(std::span<const char>{packed});
      psio::pssz_view<Block> view{std::span<const char>{packed}};
      CHECK(bytes(view.header()) == psio::to_pssz(block.header));
      CHECK(bytes(view.transactions()) == psio::to_pssz(block.transactions));
      CHECK(bytes(view.subjectiveData()) == psio::to_pssz(block.subjectiveData));
      // each transaction: the bytes its id is the hash of
      std::size_t i = 0;
      for (auto trx : view.transactions())
      {
         REQUIRE(i < block.transactions.size());
         auto own = block.transactions[i].bytes();
         CHECK(bytes(trx) == std::vector<char>(own.begin(), own.end()));
         ++i;
      }
      CHECK(i == block.transactions.size());
      withTransactions += i != 0;
      if (block.proofs)
      {
         auto proofs = view.proofs();
         REQUIRE(!!proofs);
         CHECK(bytes(*proofs) == psio::to_pssz(*block.proofs));
         ++withProofs;
      }
      else
         CHECK(!view.proofs());
      if (block.failedEvents)
      {
         auto record = view.failedEvents();
         REQUIRE(!!record);
         CHECK(bytes(*record) == *block.failedEvents);
         ++withFailedEvents;
      }
      else
         CHECK(!view.failedEvents());
      if (block.deltaCommits)
      {
         auto commits = view.deltaCommits();
         REQUIRE(!!commits);
         CHECK(bytes(*commits) == psio::to_pssz(*block.deltaCommits));
         ++withCommits;
      }
      else
         CHECK(!view.deltaCommits());
   };
   for (const auto& c : doc["blocks"].GetArray())
   {
      INFO("block: " << c["name"].GetString());
      check(unhex(c["block"]));
      check(unhex(c["blockWithoutProofs"]));
   }
   check(unhex(doc["stored"]["block"]));
   // a block with every optional section
   {
      auto block = psio::from_pssz<Block>(std::span<const char>{unhex(doc["stored"]["block"])});
      if (!block.proofs)
         block.proofs.emplace(block.transactions.size());
      block.failedEvents = std::vector<char>{1, 2, 3, 4, 5};
      DeltaCommit commit;
      commit.producer = AccountNumber{"prod"};
      commit.through  = 16;
      commit.commit   = Checksum256{{1, 2, 3}};
      commit.proof    = std::vector<char>{9, 8, 7};
      block.deltaCommits.emplace().push_back(commit);
      block.deltaCommits->push_back(commit);
      check(psio::to_pssz(block));
      // (sections that are there and empty)
      block.failedEvents->clear();
      block.deltaCommits->clear();
      check(psio::to_pssz(block));
   }
   CHECK(withTransactions >= 1);
   CHECK(withProofs >= 1);
   CHECK(withFailedEvents >= 2);
   CHECK(withCommits >= 2);
}

// P (doc/consensus/header-v2.md, L2 and section 4) for the block log row,
// the body check and trxHash's part of commits: they are of the bytes
// received. For every combination of the sections a block may have, the
// row made from the block's packed bytes is the row made from the block
// read, the members found in the bytes are the members' packings, and the
// received body matches its header. And with a part of commits that is
// not what packing gives (a reader that skips reads it; L3 refuses the
// block, so this is seen only below L3), the row holds, and the hash is
// over, the bytes that came, not the commits packed again. The twin of
// a_row_and_the_hash_of_the_commits_are_of_the_bytes_received
// (rust/psibase/src/block_store.rs).
TEST_CASE("block sections: a row and the hash of the commits are of the bytes received",
          "[block][block-sections][views][received]")
{
   auto vec    = [](std::span<const char> bytes) { return std::vector<char>(bytes.begin(), bytes.end()); };
   auto commit = [](char n)
   {
      DeltaCommit c;
      c.producer = AccountNumber{"prod"};
      c.through  = 255;
      c.commit.fill(static_cast<unsigned char>(n));
      c.proof = {9, 8, n};
      return c;
   };
   auto makeBlock = [](int count)
   {
      Block block;
      block.header.blockNum = 9;
      block.header.producer = AccountNumber{"prod"};
      block.proofs.emplace();
      for (int n = 0; n < count; ++n)
      {
         Transaction trx;
         trx.actions.push_back(Action{.sender  = AccountNumber{"alice"},
                                      .service = AccountNumber{"tokens"},
                                      .method  = MethodNumber{"credit"},
                                      .rawData = std::vector<char>(9, static_cast<char>(n))});
         block.transactions.push_back(psio::shared_pssz<Transaction>{trx});
         block.subjectiveData.push_back({std::vector<char>(8, 7), {}});
         block.proofs->push_back({std::vector<char>(64, static_cast<char>(0xee))});
      }
      block.proofHash = Block::proofHashOf(*block.proofs);
      return block;
   };
   auto viewed = [](const std::vector<char>& packed)
   { return Block::bodyMatchesHeader(psio::pssz_view<Block>{std::span<const char>{packed}}); };

   int seen = 0;
   for (bool proofs : {false, true})
      for (int failed = 0; failed < 3; ++failed)
         for (int commits = 0; commits < 3; ++commits)
            for (int count : {0, 2})
            {
               INFO("proofs " << proofs << ", failed events " << failed << ", commits " << commits
                              << ", transactions " << count);
               auto block = makeBlock(count);
               if (!proofs)
                  block.proofs.reset();
               if (failed == 1)
                  block.failedEvents.emplace();
               if (failed == 2)
                  block.failedEvents = std::vector<char>{1, 2, 3};
               for (int n = 1; n <= commits; ++n)
               {
                  if (!block.deltaCommits)
                     block.deltaCommits.emplace();
                  block.deltaCommits->push_back(commit(static_cast<char>(n)));
               }
               block.header.trxHash =
                   BlockHashes::trxHashOf(block.executionRoot(), block.proofHash);
               const auto packed = psio::to_pssz(block);
               REQUIRE(isExactPssz<Block>(packed));
               const auto parts = packedBlockParts(packed);
               CHECK(vec(parts.header) == psio::to_pssz(block.header));
               CHECK(parts.header.data() == packedBlockHeaderBytes(packed).data());
               CHECK(parts.header.size() == packedBlockHeaderBytes(packed).size());
               CHECK(vec(parts.transactions) == psio::to_pssz(block.transactions));
               CHECK(vec(parts.subjectiveData) == psio::to_pssz(block.subjectiveData));
               CHECK(std::equal(parts.proofHash.begin(), parts.proofHash.end(),
                                block.proofHash.begin(), block.proofHash.end(),
                                [](char a, unsigned char b)
                                { return static_cast<unsigned char>(a) == b; }));
               CHECK(!!parts.proofs == !!block.proofs);
               if (parts.proofs && block.proofs)
                  CHECK(vec(*parts.proofs) == psio::to_pssz(*block.proofs));
               CHECK(!!parts.failedEvents == !!block.failedEvents);
               if (parts.failedEvents && block.failedEvents)
                  CHECK(vec(*parts.failedEvents) == *block.failedEvents);
               CHECK(!!parts.deltaCommits == !!block.deltaCommits);
               if (parts.deltaCommits && block.deltaCommits)
                  CHECK(vec(*parts.deltaCommits) == psio::to_pssz(*block.deltaCommits));
               // the row of the bytes is the row of the block, in each
               // way a row is written
               const auto row = storedFromPacked(packed, std::nullopt);
               CHECK(row == toStored(block, std::nullopt));
               CHECK(storedFromPacked(packed) == toStored(block));
               CHECK(storedFromPacked(packed, 9) == toStored(block, 9));
               CHECK(psio::to_pssz(fromStored(row)) == packed);
               CHECK(viewed(packed));
               CHECK(block.bodyMatchesHeader());
#ifndef COMPILING_WASM
               // every cut of the bytes is refused or read; none is read
               // past its end
               for (std::size_t cut = 0; cut < packed.size(); ++cut)
               {
                  // (a copy of its own, so that a read past the cut is
                  // a read past an allocation)
                  const std::vector<char> shorter(packed.begin(), packed.begin() + cut);
                  try
                  {
                     const auto found = packedBlockParts(shorter);
                     CHECK(found.header.size() <= cut);
                  }
                  catch (std::exception& e)
                  {
                     CHECK(std::string_view{e.what()} == "the bytes are not those of a block");
                  }
               }
#endif
               ++seen;
            }
   CHECK(seen == 36);

   // A part of commits with a place after `proof` that no node knows.
   const std::vector<DeltaCommit> exact{commit(1)};
   const auto other = psio::to_pssz(std::vector<CommitOfLater>{
       CommitOfLater{exact[0].producer, exact[0].through, exact[0].commit, exact[0].proof, 7}});
   // (a reader that skips reads it)
   CHECK(psio::from_pssz<std::vector<DeltaCommit>>(std::span<const char>{other}) == exact);
   const auto exactBytes = psio::to_pssz(exact);
   CHECK(other != exactBytes);
   auto block         = makeBlock(1);
   block.deltaCommits = exact;
   // the block's bytes with the other part in place of the exact one: the
   // commits are the last member, so nothing else moves
   const auto packed = psio::to_pssz(block);
   REQUIRE(packed.size() > exactBytes.size());
   REQUIRE(std::equal(exactBytes.begin(), exactBytes.end(), packed.end() - exactBytes.size()));
   std::vector<char> received(packed.begin(), packed.end() - exactBytes.size());
   received.insert(received.end(), other.begin(), other.end());
   CHECK(psio::to_pssz(psio::from_pssz<Block>(std::span<const char>{received})) == packed);
   CHECK(!isExactPssz<Block>(received));  // L3 refuses it
   {
      const auto parts = packedBlockParts(received);
      REQUIRE(!!parts.deltaCommits);
      CHECK(vec(*parts.deltaCommits) == other);
      // (and a view of the block has the same bytes for the part)
      const auto commits = psio::pssz_view<Block>{std::span<const char>{received}}.deltaCommits();
      REQUIRE(!!commits);
      CHECK(vec(psio::bytes(*commits)) == other);
   }
   // the hash over the bytes that came is not the hash of the commits
   // packed again
   BlockHashes hashes{block.header.previous};
   hashes.pushTransaction({block.transactions[0].data(), block.transactions[0].size()},
                          block.subjectiveData[0]);
   hashes.pushDeltaCommits(other);
   const auto ofReceived = hashes.executionRoot();
   const auto ofRepacked = block.executionRoot();
   CHECK(!(ofReceived == ofRepacked));
   // The header goes into the received bytes where the header lies (it
   // keeps its length)
   auto putHeader = [&]
   {
      const auto header = psio::to_pssz(block.header);
      const auto lies   = packedBlockParts(received).header;
      REQUIRE(lies.size() == header.size());
      std::copy(header.begin(), header.end(), received.begin() + (lies.data() - received.data()));
      CHECK(vec(packedBlockParts(received).header) == header);
   };
   // a header that names the commits packed again is not matched by the
   // body that came, and the other way round
   block.header.trxHash = BlockHashes::trxHashOf(ofRepacked, block.proofHash);
   putHeader();
   CHECK(block.bodyMatchesHeader());
   CHECK(!viewed(received));
   block.header.trxHash = BlockHashes::trxHashOf(ofReceived, block.proofHash);
   putHeader();
   CHECK(viewed(received));
   CHECK(!block.bodyMatchesHeader());
   // and the row holds the part as it came
   for (const auto& row : {storedFromPacked(received, std::nullopt), storedFromPacked(received),
                           storedFromPacked(received, 9)})
   {
      REQUIRE(row.size() > other.size());
      CHECK(std::equal(other.begin(), other.end(), row.end() - other.size()));
      CHECK(storedBlockId(row) == packedHeaderBlockId(psio::to_pssz(block.header)));
   }
   CHECK(storedFromPacked(received, std::nullopt) != toStored(block, std::nullopt));
}

// A node holds a block it receives to its header without unpacking it
// (ForkDb::insert): the check through the view says what the check of the
// unpacked block says, for the blocks of the file and for each way a body
// can differ from its header.
TEST_CASE("block sections: the body check of a packed block is the body check of the block",
          "[block][block-sections][views]")
{
   auto        doc      = loadVectors();
   std::size_t matching = 0, refused = 0;
   // Both checks of the same bytes
   auto both = [&](const std::vector<char>& packed) -> bool
   {
      REQUIRE(psio::validate_pssz<Block>(std::span<const char>{packed}).ok());
      const bool unpacked =
          psio::from_pssz<Block>(std::span<const char>{packed}).bodyMatchesHeader();
      const bool viewed =
          Block::bodyMatchesHeader(psio::pssz_view<Block>{std::span<const char>{packed}});
      CHECK(viewed == unpacked);
      ++(viewed ? matching : refused);
      return viewed;
   };
   auto ofBlock = [&](const Block& block)
   {
      const bool result = both(psio::to_pssz(block));
      CHECK(result == block.bodyMatchesHeader());
      return result;
   };
   // What can be altered in a block whose body is its header's
   auto alterations = [&](const Block& block)
   {
      REQUIRE(ofBlock(block));
      const auto n = block.transactions.size();
      if (n)
      {
         auto altered = block;
         altered.subjectiveData[0].push_back({});
         CHECK(!ofBlock(altered));
         altered = block;
         altered.subjectiveData[n - 1].push_back({'s'});
         CHECK(!ofBlock(altered));
         altered = block;
         altered.transactions[n - 1] = psio::shared_pssz<Transaction>{Transaction{}};
         CHECK(!ofBlock(altered));
         altered = block;
         altered.subjectiveData.pop_back();
         CHECK(!ofBlock(altered));
         altered = block;
         altered.transactions.pop_back();
         CHECK(!ofBlock(altered));
         if (block.proofs)
         {
            altered = block;
            (*altered.proofs)[0].push_back({'x'});
            CHECK(!ofBlock(altered));
            altered = block;
            altered.proofs->pop_back();
            CHECK(!ofBlock(altered));
         }
      }
      if (n > 1)
      {
         // the same items in another order
         auto altered = block;
         std::swap(altered.transactions[0], altered.transactions[n - 1]);
         std::swap(altered.subjectiveData[0], altered.subjectiveData[n - 1]);
         if (altered.proofs)
            std::swap((*altered.proofs)[0], (*altered.proofs)[n - 1]);
         CHECK(ofBlock(altered) == (block.transactions[0] == block.transactions[n - 1] &&
                                    block.subjectiveData[0] == block.subjectiveData[n - 1] &&
                                    (!block.proofs ||
                                     (*block.proofs)[0] == (*block.proofs)[n - 1])));
      }
      auto altered = block;
      altered.proofHash[0] ^= 1;
      CHECK(!ofBlock(altered));
      altered = block;
      altered.header.trxHash[31] ^= 1;
      CHECK(!ofBlock(altered));
      // a section more, or a section less, than the header commits to
      altered = block;
      if (altered.failedEvents)
         altered.failedEvents.reset();
      else
         altered.failedEvents.emplace();
      CHECK(!ofBlock(altered));
      altered = block;
      if (altered.deltaCommits)
         altered.deltaCommits.reset();
      else
         altered.deltaCommits.emplace();
      CHECK(!ofBlock(altered));
      if (block.failedEvents)
      {
         altered = block;
         altered.failedEvents->push_back(0);
         CHECK(!ofBlock(altered));
      }
      if (block.deltaCommits && !block.deltaCommits->empty())
      {
         altered = block;
         altered.deltaCommits->front().through += 1;
         CHECK(!ofBlock(altered));
         altered = block;
         altered.deltaCommits->pop_back();
         CHECK(!ofBlock(altered));
      }
   };

   for (const auto& c : doc["blocks"].GetArray())
   {
      INFO("block: " << c["name"].GetString());
      const auto packed = unhex(c["block"]);
      CHECK(both(packed));
      CHECK(both(unhex(c["blockWithoutProofs"])));
      // The hashes of the file, fed from the views
      {
         psio::pssz_view<Block> view{std::span<const char>{packed}};
         const auto             transactions   = view.transactions();
         const auto             subjectiveData = view.subjectiveData();
         const auto             proofs         = view.proofs();
         REQUIRE(!!proofs);
         REQUIRE(subjectiveData.size() == transactions.size());
         REQUIRE(proofs->size() == transactions.size());
         BlockHashes hashes{view.header().previous().unpack()};
         for (std::size_t i = 0; i < transactions.size(); ++i)
         {
            hashes.pushTransaction(psio::bytes(transactions[i]), subjectiveData[i]);
            hashes.pushProofs((*proofs)[i]);
         }
         CHECK(hashes.executionRoot() == rootOf(c));
         CHECK(hashes.proofHash() == checksum(c["proofHash"]));
         CHECK(hashes.trxHash() == checksum(c["trxHash"]));
      }
      auto block = psio::from_pssz<Block>(std::span<const char>{packed});
      alterations(block);
      block.proofs.reset();
      alterations(block);
   }
   CHECK(both(unhex(doc["stored"]["block"])));
   // With the record of failed events (made by the Rust node)
   {
      const auto& section = doc["failedEvents"];
      CHECK(both(unhex(section["block"])));
      CHECK(both(unhex(section["blockWithoutProofs"])));
      alterations(psio::from_pssz<Block>(std::span<const char>{unhex(section["block"])}));
   }
   // With every section, and with the two optional ones there and empty
   {
      auto block = psio::from_pssz<Block>(std::span<const char>{unhex(doc["stored"]["block"])});
      if (!block.proofs)
      {
         block.proofs.emplace(block.transactions.size());
         block.proofHash = Block::proofHashOf(*block.proofs);
      }
      block.failedEvents = std::vector<char>{1, 2, 3, 4, 5};
      DeltaCommit commit;
      commit.producer = AccountNumber{"prod"};
      commit.through  = 16;
      commit.commit   = Checksum256{{1, 2, 3}};
      commit.proof    = std::vector<char>{9, 8, 7};
      block.deltaCommits.emplace().push_back(commit);
      commit.producer = AccountNumber{"other"};
      block.deltaCommits->push_back(commit);
      auto seal = [](Block& b)
      { b.header.trxHash = BlockHashes::trxHashOf(b.executionRoot(), b.proofHash); };
      seal(block);
      alterations(block);
      block.failedEvents->clear();
      block.deltaCommits->clear();
      seal(block);
      alterations(block);
   }
   // Bytes that are not what this code packs: a member after the last
   // one it knows. Both checks read the same block from them.
   {
      const auto block =
          psio::from_pssz<Block>(std::span<const char>{unhex(doc["failedEvents"]["block"])});
      REQUIRE(!block.transactions.empty());
      BlockAndMore more{block.header,       block.transactions, block.subjectiveData,
                        block.proofHash,    block.proofs,       block.failedEvents,
                        block.deltaCommits, std::vector<char>{'m', 'o', 'r', 'e'}};
      auto         packed = psio::to_pssz(more);
      CHECK(packed != psio::to_pssz(block));
      CHECK(!psio::validate_strict<Block>(psio::pssz{}, std::span<const char>{packed}).ok());
      CHECK(psio::to_pssz(psio::from_pssz<Block>(std::span<const char>{packed})) ==
            psio::to_pssz(block));
      CHECK(both(packed));
      more.subjectiveData[0].push_back({'x'});
      CHECK(!both(psio::to_pssz(more)));
   }
   CHECK(matching >= 10);
   CHECK(refused >= 30);
}

TEST_CASE("block sections: the record of failed events", "[block][block-sections][failed-events]")
{
   using Catch::Matchers::Equals;
   using Catch::Matchers::StartsWith;
   auto        doc     = loadVectors();
   const auto& section = doc["failedEvents"];
   const auto  record  = unhex(section["failedEvents"]);
   // The block of `blocks` the section was put on
   const rapidjson::Value* found = nullptr;
   for (const auto& c : doc["blocks"].GetArray())
      if (std::string_view{c["name"].GetString()} == section["of"].GetString())
         found = &c;
   REQUIRE(found);
   const auto& of = *found;

   // M3: the record is a leaf of its own kind, after the last
   // transaction's
   const auto previous =
       psio::from_pssz<BlockHeader>(std::span<const char>{unhex(of["header"])}).previous;
   {
      auto leaves = leavesOf(of);
      leaves.push_back(tree_by_hand::failedEventsLeaf(record));
      CHECK(leaves == leavesOf(section));
      CHECK(tree_by_hand::rootBytes(previous, leaves) == unhex(section["executionRoot"]));
      CHECK(tree_by_hand::trxHash(unhex(section["executionRoot"]), checksum(of["proofHash"])) ==
            checksum(section["trxHash"]));
      CHECK(psio::from_pssz<BlockHeader>(std::span<const char>{unhex(section["header"])})
                .previous == previous);
   }
   // The tree is fed in order: each transaction as it joins the block,
   // the section once, after the last
   {
      BlockHashes hashes{previous};
      for (const auto& t : of["transactions"].GetArray())
      {
         hashes.pushTransaction(unhex(t["transaction"]), list(t["subjectiveData"]));
         hashes.pushProofs(list(t["proofs"]));
      }
      CHECK(hashes.executionRoot() == rootOf(of));
      auto withSection = hashes;
      withSection.pushFailedEvents(record);
      CHECK(withSection.executionRoot() == rootOf(section));
      CHECK(withSection.proofHash() == checksum(of["proofHash"]));
      CHECK(withSection.trxHash() == checksum(section["trxHash"]));
      // (the copy was fed, not what it was copied from)
      CHECK(hashes.trxHash() == checksum(of["trxHash"]));
   }

   // The block, with and without its proofs section
   const auto packed        = unhex(section["block"]);
   const auto packedWithout = unhex(section["blockWithoutProofs"]);
   REQUIRE(psio::validate_pssz<Block>(std::span<const char>{packed}).ok());
   REQUIRE(psio::validate_pssz<Block>(std::span<const char>{packedWithout}).ok());
   auto with     = psio::from_pssz<Block>(std::span<const char>{packed});
   auto stripped = psio::from_pssz<Block>(std::span<const char>{packedWithout});
   REQUIRE(with.failedEvents.has_value());
   CHECK(*with.failedEvents == record);
   CHECK(!with.deltaCommits.has_value());
   CHECK(psio::to_pssz(with) == packed);
   CHECK(psio::to_pssz(stripped) == packedWithout);
   {
      // M2, 5: the section travels without the proofs
      auto bare = with;
      bare.proofs.reset();
      CHECK(psio::to_pssz(bare) == packedWithout);
   }
   CHECK(!stripped.proofs.has_value());
   CHECK(stripped.failedEvents == with.failedEvents);
   CHECK(psio::to_pssz(with.header) == unhex(section["header"]));
   CHECK(with.header.trxHash == checksum(section["trxHash"]));
   CHECK(with.executionRoot() == rootOf(section));
   CHECK(stripped.executionRoot() == rootOf(section));
   CHECK(with.bodyMatchesHeader());
   CHECK(stripped.bodyMatchesHeader());
   CHECK(BlockInfo{with.header}.blockId == checksum(section["blockId"]));

   // Without the section the block is the block of `blocks`: its bytes,
   // its header and its id
   {
      auto absent = with;
      absent.failedEvents.reset();
      // (the header commits to the section)
      CHECK(!absent.bodyMatchesHeader());
      absent.header.trxHash = checksum(of["trxHash"]);
      CHECK(absent.bodyMatchesHeader());
      CHECK(psio::to_pssz(absent) == unhex(of["block"]));
      CHECK(BlockInfo{absent.header}.blockId == checksum(section["blockIdWithoutTheSection"]));
      CHECK(checksum(section["blockIdWithoutTheSection"]) == checksum(of["blockId"]));
      CHECK(checksum(section["blockId"]) != checksum(of["blockId"]));
   }
   // A record that is changed, or put on a block that has none, is not
   // the header's
   {
      auto changed = with;
      (*changed.failedEvents)[4] ^= 1;
      CHECK(!changed.bodyMatchesHeader());
      const auto ofPacked = unhex(of["block"]);
      auto       added    = psio::from_pssz<Block>(std::span<const char>{ofPacked});
      CHECK(added.bodyMatchesHeader());
      added.failedEvents = record;
      CHECK(!added.bodyMatchesHeader());
      // (an empty record is a section too: it is hashed)
      added.failedEvents.emplace();
      CHECK(!added.bodyMatchesHeader());
   }

   // Signed
   {
      const auto signedBytes = unhex(section["signedBlock"]);
      auto       signedBlock = psio::from_pssz<SignedBlock>(std::span<const char>{signedBytes});
      CHECK(psio::to_pssz(signedBlock.block) == packed);
      CHECK(psio::to_pssz(signedBlock) == signedBytes);
      const auto signedWithout = unhex(section["signedBlockWithoutProofs"]);
      auto strippedSigned      = psio::from_pssz<SignedBlock>(std::span<const char>{signedWithout});
      CHECK(psio::to_pssz(strippedSigned.block) == packedWithout);
      CHECK(psio::to_pssz(strippedSigned) == signedWithout);
      CHECK(strippedSigned.signature == signedBlock.signature);
   }

   // M4, S8: the stored form has a fourth part, as it is
   const auto        row        = unhex(section["storedPlain"]);
   const auto        rowWithout = unhex(section["storedPlainWithoutProofs"]);
   const auto        ofRow      = unhex(of["storedPlain"]);
   std::vector<char> fourth{static_cast<char>(storedPartPlain)};
   putLe32(fourth, record.size());
   fourth.insert(fourth.end(), record.begin(), record.end());
   {
      // the row of the block of `blocks` with this header, and the part
      const auto ofHeader = unhex(of["header"]);
      const auto header   = unhex(section["header"]);
      REQUIRE(ofHeader.size() == header.size());
      auto byHand = ofRow;
      std::copy(header.begin(), header.end(), byHand.begin() + 5);
      byHand.insert(byHand.end(), fourth.begin(), fourth.end());
      CHECK(row == byHand);
   }
   CHECK(toStored(with, std::nullopt) == row);
   CHECK(toStored(stripped, std::nullopt) == rowWithout);
   // (of the bytes as they came: the Rust node's row, byte for byte)
   CHECK(storedFromPacked(packed, std::nullopt) == row);
   CHECK(storedFromPacked(packedWithout, std::nullopt) == rowWithout);
   CHECK(psio::to_pssz(fromStored(row)) == packed);
   CHECK(psio::to_pssz(fromStored(rowWithout)) == packedWithout);
   CHECK(storedWithoutProofs(row) == rowWithout);
   CHECK(storedWithoutProofs(rowWithout) == rowWithout);
   {
      auto parts = storedParts(row);
      CHECK(parts[3] == StoredPart{storedPartPlain, record.size()});
      CHECK(parts[4] == StoredPart{});
      CHECK(storedParts(rowWithout)[2] == StoredPart{});
      CHECK(storedParts(rowWithout)[3] == parts[3]);
      CHECK(storedParts(ofRow)[3] == StoredPart{});
      // W5, step 1: the fourth part's length is in the sum
      std::size_t said = 0;
      for (const auto& part : parts)
         said += part.size;
      CHECK(said == parts[0].size + parts[1].size + parts[2].size + record.size());
      CHECK(psio::to_pssz(fromStoredWithin(row, said)) == packed);
#ifndef COMPILING_WASM
      CHECK_THROWS_WITH(
          fromStoredWithin(row, said - 1),
          Equals("block log row is not a stored block: its parts say they are longer than a "
                 "block may be"));
#endif
   }
   // This library's own row, whatever it deflates, ends with the part as
   // it is and reads back the same; so does the row compressed later
   for (const auto& mine : {toStored(with), toStored(with, 9), toStored(stripped)})
   {
      REQUIRE(mine.size() > fourth.size());
      CHECK(std::equal(fourth.begin(), fourth.end(), mine.end() - fourth.size()));
      CHECK(fromStored(mine).failedEvents == with.failedEvents);
   }
   CHECK(psio::to_pssz(fromStored(toStored(with))) == packed);
   if (auto compressed = compressStored(row))
   {
      CHECK(psio::to_pssz(fromStored(*compressed)) == packed);
      CHECK(std::equal(fourth.begin(), fourth.end(), compressed->end() - fourth.size()));
   }

   // S8: 00 and 02 are not forms of a row's last part, and nothing
   // follows it
   const auto& refused = section["notStored"];
   REQUIRE(refused.Size() == 3);
   for (const auto& c : refused.GetArray())
   {
      INFO("not stored: " << c["why"].GetString());
      const auto  bad = unhex(c["row"]);
#ifndef COMPILING_WASM
      const char* why = "block log row is not a stored block: it has bytes after its last part";
      CHECK_THROWS_WITH(fromStored(bad), Equals(why));
      CHECK_THROWS_WITH(storedParts(bad), Equals(why));
      CHECK_THROWS_WITH(fromStoredWithin(bad, 16 * 1024 * 1024), Equals(why));
      CHECK_THROWS_WITH(storedWithoutProofs(bad), Equals(why));
      CHECK_THROWS_WITH(compressStored(bad), Equals(why));
#endif
      // (the header is read from a row's first bytes whatever follows)
      CHECK(psio::to_pssz(storedHeader(bad)) == unhex(section["header"]));
   }
}
