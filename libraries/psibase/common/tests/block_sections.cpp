// A block's body in three sections and its hashes
// (doc/consensus/block-sections.md, sections 1, 2, 3 and 9): the `blocks`
// of doc/consensus/vectors/block-sections.json, which the Rust node makes
// and reads.

#include <psibase/block.hpp>
#include <psibase/blockStore.hpp>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>
#include <fstream>
#include <psio/pssz.hpp>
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

   std::vector<std::vector<char>> list(const rapidjson::Value& v)
   {
      std::vector<std::vector<char>> result;
      for (const auto& item : v.GetArray())
         result.push_back(unhex(item));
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

      // The hashes, fed a transaction at a time from what the case lists
      BlockHashes hashes;
      for (const auto& t : c["transactions"].GetArray())
      {
         auto trx = unhex(t["transaction"]);
         CHECK(sha256(trx.data(), trx.size()) == checksum(t["id"]));
         hashes.pushTransaction(trx, list(t["subjectiveData"]));
         hashes.pushProofs(list(t["proofs"]));
      }
      CHECK(hashes.executionHash() == checksum(c["executionHash"]));
      CHECK(hashes.proofHash() == checksum(c["proofHash"]));
      CHECK(hashes.trxHash() == checksum(c["trxHash"]));
      {
         auto pre = unhex(c["executionPreimage"]);
         CHECK(sha256(pre.data(), pre.size()) == checksum(c["executionHash"]));
         pre = unhex(c["proofPreimage"]);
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
      CHECK(block.executionHash() == checksum(c["executionHash"]));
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
      auto plainParts = storedParts(rowPlain);
      for (int i = 0; i < 3; ++i)
         CHECK(plainParts[i].size == parts[i].size);
      CHECK(fromStoredWithin(row, parts[0].size + parts[1].size + parts[2].size).header.blockNum ==
            block.header.blockNum);
      CHECK_THROWS_WITH(
          fromStoredWithin(row, parts[0].size + parts[1].size + parts[2].size - 1),
          StartsWith("block log row is not a stored block: its parts say they are longer"));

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
   }

   // Rows a reader refuses
   const auto& refused = doc["notStored"];
   REQUIRE(refused.Size() == 5);
   for (const auto& c : refused.GetArray())
   {
      INFO("not stored: " << c["why"].GetString());
      const auto row = unhex(c["row"]);
      CHECK_THROWS_WITH(fromStored(row), StartsWith("block log row is not a stored block: "));
      CHECK_THROWS_WITH(storedParts(row), StartsWith("block log row is not a stored block: "));
   }
}
