// Attesting a delta set (doc/consensus/delta-set-attestation.md, section
// 3): the packed forms of doc/consensus/vectors/delta-attest.json, which
// the Rust node makes and reads
// (rust/node/psinode-net/tests/delta_attest_vectors.rs).

#include <psibase/block.hpp>
#include <psibase/blockStore.hpp>

#include <rapidjson/document.h>
#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>
#include <fstream>
#include <psio/pssz.hpp>
#include <string>
#include <vector>

using namespace psibase;

namespace
{
   rapidjson::Document loadVectors()
   {
      std::ifstream in{PSIBASE_DELTA_ATTEST_VECTORS, std::ios::binary};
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

   void putLe32(std::vector<char>& out, std::size_t n)
   {
      for (int i = 0; i < 4; ++i)
         out.push_back(static_cast<char>(n >> (8 * i)));
   }

   // The row's last part of a block with commits: 01, the length, the
   // PSSZ of the list
   std::vector<char> commitsPart(const std::vector<char>& packedList)
   {
      std::vector<char> part{static_cast<char>(storedPartPlain)};
      putLe32(part, packedList.size());
      part.insert(part.end(), packedList.begin(), packedList.end());
      return part;
   }
}  // namespace

TEST_CASE("delta attest: a commit, packed", "[delta-attest]")
{
   auto        doc    = loadVectors();
   const auto& c      = doc["commit"];
   const auto  packed = unhex(c["packed"]);
   REQUIRE(psio::validate_pssz<DeltaCommit>(std::span<const char>{packed}).ok());
   auto commit = psio::from_pssz<DeltaCommit>(std::span<const char>{packed});
   CHECK(commit.producer == AccountNumber{c["producer"].GetString()});
   CHECK(std::to_string(commit.producer.value) == c["producerNumber"].GetString());
   CHECK(commit.through == c["through"].GetUint());
   CHECK(commit.commit == checksum(c["hash"]));
   CHECK(commit.proof == unhex(c["proof"]));
   CHECK(psio::to_pssz(commit) == packed);
   // made here from its members
   DeltaCommit made{.producer = AccountNumber{c["producer"].GetString()},
                    .through  = c["through"].GetUint(),
                    .commit   = checksum(c["hash"]),
                    .proof    = unhex(c["proof"])};
   CHECK(made == commit);
   CHECK(psio::to_pssz(made) == packed);
}

// A block with commits to delta sets: the section is the last member, the
// execution hash covers it after the record of failed events, and the
// stored block has it as a fifth part
TEST_CASE("delta attest: blocks with commits", "[delta-attest][block-sections][stored]")
{
   using Catch::Matchers::Equals;
   auto        doc    = loadVectors();
   const auto& blocks = doc["blocks"];
   REQUIRE(blocks.Size() == 3);
   std::size_t withCommits = 0, withRecord = 0;
   for (const auto& c : blocks.GetArray())
   {
      const auto packed = unhex(c["block"]);
      const auto row    = unhex(c["stored"]);
      INFO("block of " << packed.size() << " bytes");
      REQUIRE(psio::validate_pssz<Block>(std::span<const char>{packed}).ok());
      auto block = psio::from_pssz<Block>(std::span<const char>{packed});
      CHECK(psio::to_pssz(block) == packed);

      // The two sections are as the case says
      REQUIRE(block.failedEvents.has_value() == !c["failedEvents"].IsNull());
      REQUIRE(block.deltaCommits.has_value() == !c["deltaCommits"].IsNull());
      if (block.failedEvents)
         CHECK(*block.failedEvents == unhex(c["failedEvents"]));
      if (block.deltaCommits)
      {
         CHECK(!block.deltaCommits->empty());
         CHECK(psio::to_pssz(*block.deltaCommits) == unhex(c["deltaCommits"]));
      }
      withCommits += block.deltaCommits.has_value();
      withRecord += block.failedEvents.has_value();

      // The hashes: no transaction, then ff ff ff ff and the record, then
      // fe ff ff ff and the packed list, each with its length
      {
         std::vector<char> preimage;
         BlockHashes       hashes;
         if (block.failedEvents)
         {
            preimage.insert(preimage.end(), 4, '\xff');
            putLe32(preimage, block.failedEvents->size());
            preimage.insert(preimage.end(), block.failedEvents->begin(), block.failedEvents->end());
            hashes.pushFailedEvents(*block.failedEvents);
         }
         if (block.deltaCommits)
         {
            auto list = unhex(c["deltaCommits"]);
            preimage.push_back('\xfe');
            preimage.insert(preimage.end(), 3, '\xff');
            putLe32(preimage, list.size());
            preimage.insert(preimage.end(), list.begin(), list.end());
            hashes.pushDeltaCommits(list);
         }
         CHECK(sha256(preimage.data(), preimage.size()) == checksum(c["executionHash"]));
         CHECK(hashes.executionHash() == checksum(c["executionHash"]));
         CHECK(block.executionHash() == checksum(c["executionHash"]));
         CHECK(BlockHashes::trxHashOf(checksum(c["executionHash"]), block.proofHash) ==
               checksum(c["trxHash"]));
         CHECK(block.header.trxHash == checksum(c["trxHash"]));
      }
      CHECK(block.bodyMatchesHeader());
      // The header commits to the commits: without them, or with one of
      // them changed, or in another order, the body is not the header's
      if (block.deltaCommits)
      {
         auto altered = block;
         altered.deltaCommits.reset();
         CHECK(!altered.bodyMatchesHeader());
         altered = block;
         altered.deltaCommits->front().through += 1;
         CHECK(!altered.bodyMatchesHeader());
         altered = block;
         altered.deltaCommits->front().proof.push_back(0);
         CHECK(!altered.bodyMatchesHeader());
         if (block.deltaCommits->size() > 1)
         {
            altered = block;
            std::swap(altered.deltaCommits->front(), altered.deltaCommits->back());
            CHECK(!altered.bodyMatchesHeader());
         }
      }

      // The stored block: written as the file has it, read back the same
      CHECK(toStored(block, std::nullopt) == row);
      CHECK(psio::to_pssz(fromStored(row)) == packed);
      CHECK(psio::to_pssz(fromStored(toStored(block))) == packed);
      CHECK(psio::to_pssz(fromStored(toStored(block, 9))) == packed);
      auto parts = storedParts(row);
      CHECK(parts[2].kind == storedPartPlain);
      if (block.failedEvents)
         CHECK(parts[3] == StoredPart{storedPartPlain, block.failedEvents->size()});
      else
         CHECK(parts[3] == StoredPart{});
      if (block.deltaCommits)
      {
         auto list = unhex(c["deltaCommits"]);
         CHECK(parts[4] == StoredPart{storedPartPlain, list.size()});
         // the fifth part is the row's last bytes, as it is; before it,
         // 00 where the block has no record of failed events
         auto part = commitsPart(list);
         REQUIRE(row.size() > part.size() + 1);
         CHECK(std::equal(part.begin(), part.end(), row.end() - part.size()));
         if (!block.failedEvents)
            CHECK(row[row.size() - part.size() - 1] == static_cast<char>(storedPartAbsent));
         // W5, step 1: its length is in the sum
         std::size_t said = 0;
         for (const auto& p : parts)
            said += p.size;
         CHECK(psio::to_pssz(fromStoredWithin(row, said)) == packed);
         CHECK_THROWS_WITH(
             fromStoredWithin(row, said - 1),
             Equals("block log row is not a stored block: its parts say they are longer than a "
                    "block may be"));
      }
      else
      {
         CHECK(parts[4] == StoredPart{});
      }
      // Without the proofs section the block keeps both: a node needs
      // them to execute the block
      {
         auto bare = block;
         bare.proofs.reset();
         CHECK(bare.bodyMatchesHeader());
         auto bareRow = storedWithoutProofs(row);
         CHECK(bareRow == toStored(bare, std::nullopt));
         auto read = fromStored(bareRow);
         CHECK(!read.proofs.has_value());
         CHECK(read.failedEvents == block.failedEvents);
         CHECK(read.deltaCommits == block.deltaCommits);
         CHECK(psio::to_pssz(read) == psio::to_pssz(bare));
         auto bareParts = storedParts(bareRow);
         CHECK(bareParts[2] == StoredPart{});
         CHECK(bareParts[3] == parts[3]);
         CHECK(bareParts[4] == parts[4]);
      }
      // The compressor keeps every part after the proofs as it is
      if (auto compressed = compressStored(row))
         CHECK(psio::to_pssz(fromStored(*compressed)) == packed);
   }
   // (the file has a block with commits alone, one with both sections,
   // and one with the record alone)
   CHECK(withCommits == 2);
   CHECK(withRecord == 2);
   {
      auto a = unhex(blocks[0]["executionHash"]);
      auto b = unhex(blocks[1]["executionHash"]);
      CHECK(a != b);
   }

   // Rows a reader refuses: 00 for the failed events and nothing after
   // it; a fifth part of four zero bytes; bytes after the commits.
   // (The file's maker calls the second an empty list of commits. It is
   // not one: the PSSZ of an empty list is no bytes, and 00 00 00 00 is
   // not the PSSZ of any list of commits, here or in the Rust library.
   // The row of an empty list is made below.)
   const auto& refused = doc["notStored"];
   REQUIRE(refused.Size() == 3);
   const char* afterLast = "block log row is not a stored block: it has bytes after its last part";
   const char* notAList =
       "block log row is not a stored block: its part of commits to delta "
       "sets is not a list of commits";
   const char* emptyList =
       "block log row is not a stored block: its part of commits to delta "
       "sets is an empty list";
   const char* why[3] = {afterLast, notAList, afterLast};
   for (rapidjson::SizeType i = 0; i < refused.Size(); ++i)
   {
      INFO("not stored: " << i);
      const auto bad = unhex(refused[i]);
      CHECK_THROWS_WITH(fromStored(bad), Equals(why[i]));
      CHECK_THROWS_WITH(fromStoredWithin(bad, 16 * 1024 * 1024), Equals(why[i]));
   }
   // (the kinds and lengths of the second row are a row's: only the
   // reader of the block looks into the part)
   CHECK_THROWS_WITH(storedParts(unhex(refused[0])), Equals(afterLast));
   CHECK(storedParts(unhex(refused[1]))[4] == StoredPart{storedPartPlain, 4});
   CHECK_THROWS_WITH(storedParts(unhex(refused[2])), Equals(afterLast));

   // A fifth part that is not a list of commits, and one that is not 01
   {
      const auto row  = unhex(blocks[0]["stored"]);
      const auto list = unhex(blocks[0]["deltaCommits"]);
      auto       part = commitsPart(list);
      auto       cut  = row;
      cut.resize(row.size() - part.size());
      {
         // the same length, and no list of commits has these bytes
         auto              other = cut;
         std::vector<char> junk(list.size(), '\xff');
         auto              bad = commitsPart(junk);
         other.insert(other.end(), bad.begin(), bad.end());
         CHECK_THROWS_WITH(fromStored(other), Equals(notAList));
      }
      for (char kind : {char(storedPartAbsent), char(storedPartDeflate), char(3)})
      {
         auto bad                      = row;
         bad[row.size() - part.size()] = kind;
         CHECK_THROWS_WITH(fromStored(bad), Equals(afterLast));
         CHECK_THROWS_WITH(storedParts(bad), Equals(afterLast));
      }
      // The empty list: a fifth part of no bytes. A block that has one
      // is written as it is, and its row is not read back.
      auto block = fromStored(row);
      block.deltaCommits.emplace();
      auto emptyRow = toStored(block, std::nullopt);
      {
         auto expected = cut;
         for (char byte : {char(storedPartPlain), char(0), char(0), char(0), char(0)})
            expected.push_back(byte);
         CHECK(emptyRow == expected);
      }
      CHECK_THROWS_WITH(fromStored(emptyRow), Equals(emptyList));
      CHECK(storedParts(emptyRow)[4] == StoredPart{storedPartPlain, 0});
   }
}
