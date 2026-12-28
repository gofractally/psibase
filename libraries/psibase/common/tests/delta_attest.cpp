// Attesting a delta set (doc/consensus/delta-set-attestation.md, sections
// 3 and 9, "The forms"): the packed forms of
// doc/consensus/vectors/delta-attest.json, which the Rust node makes and
// reads (rust/node/psinode-net/tests/delta_attest_vectors.rs). Its
// `messages` are held in libraries/net/test/test_delta_attest.cpp.
//
// Built for wasm too (psibase-common-tests under the build's tester). There
// a refusal ends the program instead of throwing, so the lines that expect
// one are the native build's alone (#ifndef COMPILING_WASM).

#include "tree_by_hand.hpp"

#include <psibase/block.hpp>
#include <psibase/blockStore.hpp>
#include <psibase/nativeTables.hpp>

#include <rapidjson/document.h>
#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>
#include <algorithm>
#include <fstream>
#include <psio/key.hpp>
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

   void putLe64(std::vector<char>& out, std::uint64_t n)
   {
      for (int i = 0; i < 8; ++i)
         out.push_back(static_cast<char>(n >> (8 * i)));
   }

   // A key's bytes (a key of fixed size is an array)
   template <typename T>
   std::vector<char> keyOf(const T& value)
   {
      auto key = psio::to_key(value);
      return {key.begin(), key.end()};
   }

   // Keys are compared as unsigned bytes
   bool keyLess(const std::vector<char>& a, const std::vector<char>& b)
   {
      return std::lexicographical_compare(
          a.begin(), a.end(), b.begin(), b.end(),
          [](char x, char y) { return static_cast<unsigned char>(x) < static_cast<unsigned char>(y); });
   }

   // A packed header with one more place after its last, which holds
   // nothing: every offset is four further, and the new one is the end
   std::vector<char> withEmptyLastPlace(const std::vector<char>& packed)
   {
      const std::size_t fixedMembers = 152;
      std::uint32_t     fixed;
      std::memcpy(&fixed, packed.data(), 4);
      const auto        places = (fixed - fixedMembers) / 4;
      std::vector<char> out;
      putLe32(out, fixed + 4);
      out.insert(out.end(), packed.begin() + 4, packed.begin() + 4 + fixedMembers);
      for (std::size_t i = 0; i < places; ++i)
      {
         std::uint32_t offset;
         std::memcpy(&offset, packed.data() + 4 + fixedMembers + 4 * i, 4);
         putLe32(out, offset + 4);
      }
      putLe32(out, packed.size() - 4 + 4);
      out.insert(out.end(), packed.begin() + 4 + fixed, packed.end());
      return out;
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

// `commit` of a DeltaCommit and the bytes its proof signs
TEST_CASE("delta attest: the commit's hash and what its proof signs", "[delta-attest]")
{
   auto                doc = loadVectors();
   const auto&         c   = doc["commit"];
   const auto          set = checksum(c["set"]);
   const AccountNumber producer{c["producer"].GetString()};
   const BlockNum      through = c["through"].GetUint();
   const auto          hash    = checksum(c["hash"]);
   // the file's set id is the hash of the text its maker names
   {
      const std::string_view text = "a delta set";
      CHECK(sha256(text.data(), text.size()) == set);
   }

   // 44 bytes: the set id, the producer's number and the checkpoint,
   // both little-endian
   std::vector<char> preimage(set.begin(), set.end());
   putLe64(preimage, producer.value);
   putLe32(preimage, through);
   REQUIRE(preimage.size() == 44);
   CHECK(sha256(preimage.data(), preimage.size()) == hash);
   CHECK(deltaCommitHash(set, producer, through) == hash);
   // Another set, producer or checkpoint is another commit
   {
      auto other = set;
      other[31] ^= 1;
      CHECK(deltaCommitHash(other, producer, through) != hash);
      CHECK(deltaCommitHash(set, AccountNumber{"bob"}, through) != hash);
      CHECK(deltaCommitHash(set, producer, through + 1) != hash);
   }

   // 60 bytes: psibase.dcommit and a zero byte, the producer's number,
   // the checkpoint, the commit
   const auto signedBytes = unhex(c["signed"]);
   REQUIRE(signedBytes.size() == 60);
   CHECK(deltaCommitSigned(producer, through, hash) == signedBytes);
   std::vector<char> byHand;
   for (char ch : std::string_view{"psibase.dcommit"})
      byHand.push_back(ch);
   byHand.push_back(0);
   REQUIRE(byHand.size() == 16);
   putLe64(byHand, producer.value);
   putLe32(byHand, through);
   byHand.insert(byHand.end(), hash.begin(), hash.end());
   CHECK(byHand == signedBytes);
   // What is signed for one commit is signed for no other
   CHECK(deltaCommitSigned(AccountNumber{"bob"}, through, hash) != signedBytes);
   CHECK(deltaCommitSigned(producer, through + 1, hash) != signedBytes);
   CHECK(deltaCommitSigned(producer, through, set) != signedBytes);
}

// What names a delta set: 36 bytes, fixed
TEST_CASE("delta attest: DeltaSetRef, packed", "[delta-attest]")
{
   auto       doc    = loadVectors();
   const auto packed = unhex(doc["deltaSetRef"]);
   REQUIRE(packed.size() == 36);
   REQUIRE(psio::validate_pssz<DeltaSetRef>(std::span<const char>{packed}).ok());
   auto ref = psio::from_pssz<DeltaSetRef>(std::span<const char>{packed});
   CHECK(ref.through == doc["commit"]["through"].GetUint());
   CHECK(ref.id == checksum(doc["commit"]["set"]));
   CHECK(psio::to_pssz(ref) == packed);
   // the checkpoint, little-endian, then the id
   std::vector<char> byHand;
   putLe32(byHand, ref.through);
   byHand.insert(byHand.end(), ref.id.begin(), ref.id.end());
   CHECK(byHand == packed);
   // Neither a byte less nor a byte more is one
   CHECK(!psio::validate_pssz<DeltaSetRef>(std::span<const char>{packed.data(), 35}).ok());
}

// A header with deltaSet in its fourth place and no deploymentRoot
// after the fixed members, and in the block id
TEST_CASE("delta attest: headers with deltaSet", "[delta-attest][block][header-v2]")
{
   using Catch::Matchers::ContainsSubstring;
   auto        doc     = loadVectors();
   const auto& headers = doc["headers"];
   REQUIRE(headers.Size() == 3);
   const DeltaSetRef set{doc["commit"]["through"].GetUint(), checksum(doc["commit"]["set"])};
   std::vector<BlockHeader> read;
   std::size_t              withSet = 0, withDelta = 0;
   for (const auto& c : headers.GetArray())
   {
      const auto packed = unhex(c["header"]);
      const auto hashed = unhex(c["hashed"]);
      const auto id     = checksum(c["id"]);
      INFO("header of " << packed.size() << " bytes");

      REQUIRE(psio::validate_pssz<BlockHeader>(std::span<const char>{packed}).ok());
      auto header = psio::from_pssz<BlockHeader>(std::span<const char>{packed});
      CHECK(header.previousDelta.has_value() == c["previousDelta"].GetBool());
      CHECK(header.deltaSet.has_value() == c["deltaSet"].GetBool());
      if (header.deltaSet)
         CHECK(*header.deltaSet == set);
      CHECK(!header.newConsensus);
      CHECK(!header.authCode);
      CHECK(psio::to_pssz(header) == packed);
      withSet += header.deltaSet.has_value();
      withDelta += header.previousDelta.has_value();

      // The id, as every part of the node makes it, and from the packed
      // bytes alone
      CHECK(BlockInfo{header}.blockId == id);
      CHECK(headerWithoutAuthCode(packed) == hashed);
      CHECK(packedHeaderBlockNum(packed) == header.blockNum);
      CHECK(packedHeaderBlockId(packed) == id);
      CHECK(headerWithoutAuthCode(hashed) == hashed);

      // With code of the auth services the header has other bytes, and
      // the bytes hashed and the id are the same: the place of authCode
      // stays and holds 00, and every member after it is kept
      {
         auto withCode = header;
         withCode.authCode.emplace();
         withCode.authCode->push_back(BlockHeaderCode{.vmType = 0, .vmVersion = 1, .code = {6, 7}});
         const auto packedWithCode = psio::to_pssz(withCode);
         CHECK(packedWithCode != packed);
         CHECK(headerWithoutAuthCode(packedWithCode) == hashed);
         CHECK(packedHeaderBlockId(packedWithCode) == id);
         CHECK(BlockInfo{withCode}.blockId == id);
      }
      read.push_back(std::move(header));
   }
   // one with deltaSet alone, one with both, one with previousDelta alone
   CHECK(withSet == 2);
   CHECK(withDelta == 2);

   // The three are one header with the two members there or not: made
   // here from the third, they pack to the bytes of the other two
   {
      auto made     = read[2];
      made.deltaSet = set;
      CHECK(psio::to_pssz(made) == unhex(headers[1]["header"]));
      CHECK(BlockInfo{made}.blockId == checksum(headers[1]["id"]));
      made.previousDelta.reset();
      CHECK(psio::to_pssz(made) == unhex(headers[0]["header"]));
      CHECK(BlockInfo{made}.blockId == checksum(headers[0]["id"]));
   }
   // The member is in the id: without it, or naming another set or
   // another checkpoint, the header is another block's
   {
      const auto id    = checksum(headers[1]["id"]);
      auto       other = read[1];
      other.deltaSet.reset();
      CHECK(BlockInfo{other}.blockId != id);
      CHECK(BlockInfo{other}.blockId == checksum(headers[2]["id"]));
      other = read[1];
      other.deltaSet->through += 1;
      CHECK(BlockInfo{other}.blockId != id);
      other = read[1];
      other.deltaSet->id[0] ^= 1;
      CHECK(BlockInfo{other}.blockId != id);
   }
   // deltaSet is a place this program knows: a header whose fourth place
   // is its last and holds nothing is not a header (an absent last member
   // has no place)
   {
      const auto three = unhex(headers[2]["header"]);  // previousDelta is its last place
      const auto four  = withEmptyLastPlace(three);
#ifndef COMPILING_WASM
      CHECK_THROWS_WITH(headerWithoutAuthCode(four),
                        ContainsSubstring("not a packed block header"));
      CHECK_THROWS_WITH(packedHeaderBlockId(four), ContainsSubstring("not a packed block header"));
#endif
      const auto five = withEmptyLastPlace(four);
#ifndef COMPILING_WASM
      CHECK_THROWS_WITH(headerWithoutAuthCode(five), ContainsSubstring("not a packed block header"));
#endif
      // With one more place, which this program does not know, a reader
      // that skips reads the header of `three` from other bytes. They
      // are not what packing that header gives, so they are not a
      // header either: their hash would be another id for the same
      // header (doc/consensus/header-v2.md, L3; the forms of `refused`
      // of block-header-v2.json are held in exact_pssz.cpp).
      const auto six = withEmptyLastPlace(five);
      auto read6 = psio::from_pssz<BlockHeader>(std::span<const char>{six});
      CHECK(!read6.deltaSet);
      CHECK(!read6.deploymentRoot);
      CHECK(read6.previousDelta == read[2].previousDelta);
      CHECK(psio::to_pssz(read6) == three);
#ifndef COMPILING_WASM
      CHECK_THROWS_WITH(
          headerWithoutAuthCode(six),
          ContainsSubstring("its bytes are not exactly the packing of the header they hold"));
      CHECK_THROWS_WITH(packedHeaderBlockId(six), ContainsSubstring("not a packed block header"));
      // and a set that is cut short is not one
      auto cut = unhex(headers[1]["header"]);
      cut.pop_back();
      CHECK_THROWS_WITH(headerWithoutAuthCode(cut), ContainsSubstring("not a packed block header"));
#endif
   }
}

// The rows of native: a commit (table 25) and the one row of what is
// revealed and attested (table 26)
TEST_CASE("delta attest: the rows of native", "[delta-attest][native]")
{
   auto                doc = loadVectors();
   const auto&         n   = doc["native"];
   const auto&         c   = doc["commit"];
   const AccountNumber producer{c["producer"].GetString()};
   const BlockNum      through = c["through"].GetUint();
   const auto          set     = checksum(c["set"]);

   CHECK(deltaCommitTable == 25);
   CHECK(deltaAttestTable == 26);

   // The key of a commit: 00 19, 00, the checkpoint and the producer's
   // number, each big-endian: 15 bytes
   const auto commitKey = unhex(n["commitKey"]);
   REQUIRE(commitKey.size() == 15);
   CHECK(keyOf(deltaCommitKey(through, producer)) == commitKey);
   {
      std::vector<char> byHand{0, 25, 0};
      for (int i = 3; i >= 0; --i)
         byHand.push_back(static_cast<char>(through >> (8 * i)));
      for (int i = 7; i >= 0; --i)
         byHand.push_back(static_cast<char>(producer.value >> (8 * i)));
      CHECK(byHand == commitKey);
      CHECK(keyOf(deltaCommitPrefix()) == std::vector<char>{0, 25, 0});
   }
   // The rows of one checkpoint are together and the checkpoints are in
   // order, whatever the producers' numbers
   {
      const AccountNumber low{std::uint64_t{1}}, high{~std::uint64_t{0}};
      auto                key = [](BlockNum t, AccountNumber p)
      { return keyOf(deltaCommitKey(t, p)); };
      CHECK(keyLess(key(255, low), key(255, high)));
      CHECK(keyLess(key(255, high), key(256, low)));
      CHECK(keyLess(key(256, high), key(0x10000, low)));
      CHECK(keyLess(keyOf(deltaCommitPrefix()), key(0, AccountNumber{})));
   }

   // The row: 44 bytes, the commit without its proof
   const auto commitRow = unhex(n["commitRow"]);
   REQUIRE(commitRow.size() == 44);
   REQUIRE(psio::validate_pssz<DeltaCommitRow>(std::span<const char>{commitRow}).ok());
   auto row = psio::from_pssz<DeltaCommitRow>(std::span<const char>{commitRow});
   CHECK(row.producer == producer);
   CHECK(row.through == through);
   CHECK(row.commit == checksum(c["hash"]));
   CHECK(psio::to_pssz(row) == commitRow);
   CHECK(keyOf(row.key()) == commitKey);
   CHECK(DeltaCommitRow::db == DbId::native);
   {
      const auto packed = unhex(c["packed"]);
      auto       commit = psio::from_pssz<DeltaCommit>(std::span<const char>{packed});
      CHECK(DeltaCommitRow{commit.producer, commit.through, commit.commit} == row);
      // the row is the commit's bytes without the place of the proof
      std::vector<char> byHand;
      putLe64(byHand, commit.producer.value);
      putLe32(byHand, commit.through);
      byHand.insert(byHand.end(), commit.commit.begin(), commit.commit.end());
      CHECK(byHand == commitRow);
   }

   // The one row of table 26
   const auto attestKey = unhex(n["attestKey"]);
   CHECK(attestKey == std::vector<char>{0, 26, 0});
   CHECK(keyOf(deltaAttestKey()) == attestKey);
   CHECK(keyOf(DeltaAttestRow::key()) == attestKey);
   CHECK(DeltaAttestRow::db == DbId::native);
   const auto attestRow = unhex(n["attestRow"]);
   REQUIRE(psio::validate_pssz<DeltaAttestRow>(std::span<const char>{attestRow}).ok());
   auto attest = psio::from_pssz<DeltaAttestRow>(std::span<const char>{attestRow});
   CHECK(psio::to_pssz(attest) == attestRow);
   // Its members, as the file's maker sets them
   // (rust/node/psinode-net/tests/delta_attest_vectors.rs)
   const std::string_view nextText = "the next delta set";
   const DeltaSetRef      next{511, sha256(nextText.data(), nextText.size())};
   REQUIRE(attest.revealed.has_value());
   CHECK(*attest.revealed == next);
   CHECK(attest.revealedAt == 520);
   REQUIRE(attest.attested.has_value());
   CHECK(*attest.attested == DeltaSetRef{through, set});
   CHECK(attest.attestedAt == 300);
   CHECK(attest.changes == std::vector<ProducerChangeBlocks>{{300, 302}});
   // and made here from them
   DeltaAttestRow made{.revealed   = next,
                       .revealedAt = 520,
                       .attested   = DeltaSetRef{through, set},
                       .attestedAt = 300,
                       .changes    = {{300, 302}}};
   CHECK(made == attest);
   CHECK(psio::to_pssz(made) == attestRow);
   // A row that names no set yet (a block within a change of the
   // producers, nothing revealed) is read back as it was written
   {
      DeltaAttestRow early{.changes = {{2, 2}}};
      auto           packed = psio::to_pssz(early);
      REQUIRE(psio::validate_pssz<DeltaAttestRow>(std::span<const char>{packed}).ok());
      CHECK(psio::from_pssz<DeltaAttestRow>(std::span<const char>{packed}) == early);
      CHECK(packed != attestRow);
   }
}

// A block with commits to delta sets: the section is the last member, the
// transaction tree covers it after the record of failed events, and the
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

      // The tree: no transaction, then a leaf for the record and a leaf
      // for the packed list, each of its own kind
      {
         std::vector<Checksum256> leaves;
         BlockHashes              hashes{block.header.previous};
         if (block.failedEvents)
         {
            leaves.push_back(tree_by_hand::failedEventsLeaf(*block.failedEvents));
            hashes.pushFailedEvents(*block.failedEvents);
         }
         if (block.deltaCommits)
         {
            auto list = unhex(c["deltaCommits"]);
            leaves.push_back(tree_by_hand::deltaCommitsLeaf(list));
            hashes.pushDeltaCommits(list);
         }
         const auto root = unhex(c["executionRoot"]);
         CHECK(tree_by_hand::rootBytes(block.header.previous, leaves) == root);
         CHECK(hashes.executionRoot() == tree_by_hand::treeHash(root));
         CHECK(block.executionRoot() == tree_by_hand::treeHash(root));
         CHECK(tree_by_hand::trxHash(root, block.proofHash) == checksum(c["trxHash"]));
         CHECK(block.header.trxHash == checksum(c["trxHash"]));
      }
      CHECK(block.bodyMatchesHeader());
      // (the check a node makes of the bytes it received, without
      // unpacking them)
      auto packedMatches = [](const Block& b)
      {
         auto bytes = psio::to_pssz(b);
         return Block::bodyMatchesHeader(psio::pssz_view<Block>{std::span<const char>{bytes}});
      };
      CHECK(Block::bodyMatchesHeader(psio::pssz_view<Block>{std::span<const char>{packed}}));
      // The header commits to the commits: without them, or with one of
      // them changed, or in another order, the body is not the header's
      if (block.deltaCommits)
      {
         auto altered = block;
         altered.deltaCommits.reset();
         CHECK(!altered.bodyMatchesHeader());
         CHECK(!packedMatches(altered));
         altered = block;
         altered.deltaCommits->front().through += 1;
         CHECK(!altered.bodyMatchesHeader());
         CHECK(!packedMatches(altered));
         altered = block;
         altered.deltaCommits->front().proof.push_back(0);
         CHECK(!altered.bodyMatchesHeader());
         CHECK(!packedMatches(altered));
         if (block.deltaCommits->size() > 1)
         {
            altered = block;
            std::swap(altered.deltaCommits->front(), altered.deltaCommits->back());
            CHECK(!altered.bodyMatchesHeader());
            CHECK(!packedMatches(altered));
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
#ifndef COMPILING_WASM
         CHECK_THROWS_WITH(
             fromStoredWithin(row, said - 1),
             Equals("block log row is not a stored block: its parts say they are longer than a "
                    "block may be"));
#endif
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
      auto a = unhex(blocks[0]["executionRoot"]);
      auto b = unhex(blocks[1]["executionRoot"]);
      CHECK(a != b);
   }

   // Rows a reader refuses, each for the reason the file gives beside it
   // (`notStoredWhy`): 00 for the failed events and nothing after it; a
   // fifth part of four zero bytes, which is not the PSSZ of any list of
   // commits; bytes after the commits; a fifth part that is there and has
   // no byte, the empty list
   const auto& refused = doc["notStored"];
   const auto& whys    = doc["notStoredWhy"];
   REQUIRE(refused.Size() == 4);
   REQUIRE(whys.Size() == refused.Size());
   const char* afterLast = "block log row is not a stored block: it has bytes after its last part";
   const char* notAList =
       "block log row is not a stored block: its part of commits to delta "
       "sets is not a list of commits";
   const char* emptyList =
       "block log row is not a stored block: its part of commits to delta "
       "sets is an empty list";
#ifndef COMPILING_WASM
   for (rapidjson::SizeType i = 0; i < refused.Size(); ++i)
   {
      INFO("not stored: " << i);
      const auto        bad = unhex(refused[i]);
      const std::string why = std::string("block log row is not a stored block: ") +
                              whys[i].GetString();
      CHECK_THROWS_WITH(fromStored(bad), Equals(why));
      CHECK_THROWS_WITH(fromStoredWithin(bad, 16 * 1024 * 1024), Equals(why));
   }
#endif
   // the four reasons, as this reader words them
   CHECK(std::string("block log row is not a stored block: ") + whys[0].GetString() == afterLast);
   CHECK(std::string("block log row is not a stored block: ") + whys[1].GetString() == notAList);
   CHECK(std::string("block log row is not a stored block: ") + whys[2].GetString() == afterLast);
   CHECK(std::string("block log row is not a stored block: ") + whys[3].GetString() == emptyList);
   // (the kinds and lengths of the second and fourth rows are a row's:
   // only the reader of the block looks into the part)
#ifndef COMPILING_WASM
   CHECK_THROWS_WITH(storedParts(unhex(refused[0])), Equals(afterLast));
   CHECK_THROWS_WITH(storedParts(unhex(refused[2])), Equals(afterLast));
#endif
   CHECK(storedParts(unhex(refused[1]))[4] == StoredPart{storedPartPlain, 4});
   CHECK(storedParts(unhex(refused[3]))[4] == StoredPart{storedPartPlain, 0});

   // A fifth part that is not a list of commits, and one that is not 01
   {
      const auto row  = unhex(blocks[0]["stored"]);
      const auto list = unhex(blocks[0]["deltaCommits"]);
      auto       part = commitsPart(list);
      auto       cut  = row;
      cut.resize(row.size() - part.size());
#ifndef COMPILING_WASM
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
#endif
      // The empty list: a fifth part of no bytes. A block that has one
      // is written as it is, and its row is not read back (the file's
      // fourth refused row is such a row, of a block without a record).
      auto block = fromStored(row);
      block.deltaCommits.emplace();
      auto emptyRow = toStored(block, std::nullopt);
      {
         auto expected = cut;
         for (char byte : {char(storedPartPlain), char(0), char(0), char(0), char(0)})
            expected.push_back(byte);
         CHECK(emptyRow == expected);
      }
#ifndef COMPILING_WASM
      CHECK_THROWS_WITH(fromStored(emptyRow), Equals(emptyList));
#endif
      CHECK(storedParts(emptyRow)[4] == StoredPart{storedPartPlain, 0});

      // A commits part too short for a table of offsets, or with a table
      // that is not one (doc/consensus/delta-set-attestation.md, section
      // 9, the forms of a list of no entries): one to three bytes, a
      // table whose length is not a multiple of four, and a table longer
      // than the bytes. Each after 00, the place of a record of failed
      // events the block does not have. The tails of the Rust test
      // (delta_attest_vectors.rs).
      block.deltaCommits.reset();
      block.failedEvents.reset();
      const auto plain = toStored(block, std::nullopt);
      CHECK(storedParts(plain)[3] == StoredPart{});
      CHECK(storedParts(plain)[4] == StoredPart{});
#ifndef COMPILING_WASM
      CHECK_NOTHROW(fromStored(plain));
      const std::vector<std::vector<unsigned char>> tails{
          {0, 1, 1, 0, 0, 0, 0},
          {0, 1, 2, 0, 0, 0, 4, 0},
          {0, 1, 3, 0, 0, 0, 4, 0, 0},
          {0, 1, 4, 0, 0, 0, 2, 0, 0, 0},
          {0, 1, 4, 0, 0, 0, 8, 0, 0, 0}};
      for (const auto& tail : tails)
      {
         INFO("tail of " << tail.size() << " bytes");
         auto bad = plain;
         bad.insert(bad.end(), tail.begin(), tail.end());
         CHECK_THROWS_WITH(fromStored(bad), Equals(notAList));
         CHECK_THROWS_WITH(fromStoredWithin(bad, 16 * 1024 * 1024), Equals(notAList));
      }
#else
      (void)fromStored(plain);
#endif
   }
}

// Bytes are a commit only if they are exactly the packing of the commit
// read from them (doc/consensus/header-v2.md, L3): `notExact` of the
// file. Each form: the commit's bytes, a block's part of commits with it
// alone, and the stored row of a block that has that part. A reader that
// skips places it does not know reads the commit of `commit` from each;
// the node refuses each. (Message 48 with it is held in
// libraries/net/test/test_delta_attest.cpp.)
TEST_CASE("delta attest: bytes that are not exactly a commit are refused",
          "[delta-attest][stored][exact]")
{
   using Catch::Matchers::Equals;
   auto        doc    = loadVectors();
   const auto  exact  = unhex(doc["commit"]["packed"]);
   const auto  commit = exactPssz<DeltaCommit>(exact);
   const auto& forms  = doc["notExact"];
   REQUIRE(forms.IsArray());
   REQUIRE(forms.Size() == 2);
#ifndef COMPILING_WASM
   const std::string why = std::string("block log row is not a stored block: ") +
                           doc["notExactWhy"]["stored"].GetString();
#endif
   CHECK(std::string_view{doc["notExactWhy"]["stored"].GetString()} ==
         doc["notStoredWhy"][1].GetString());
   for (const auto& form : forms.GetArray())
   {
      INFO(form["what"].GetString());
      const auto raw  = unhex(form["commit"]);
      const auto part = unhex(form["deltaCommits"]);
      // a reader that skips reads the same commit from other bytes
      REQUIRE(psio::validate_pssz<DeltaCommit>(std::span<const char>{raw}).ok());
      CHECK(psio::from_pssz<DeltaCommit>(std::span<const char>{raw}) == commit);
      CHECK(raw != exact);
      CHECK(!isExactPssz<DeltaCommit>(raw));
#ifndef COMPILING_WASM
      CHECK_THROWS_WITH(exactPssz<DeltaCommit>(raw), Equals(std::string(notExactPssz)));
#endif
      // ... and the list of it
      REQUIRE(psio::validate_pssz<std::vector<DeltaCommit>>(std::span<const char>{part}).ok());
      CHECK(psio::from_pssz<std::vector<DeltaCommit>>(std::span<const char>{part}) ==
            std::vector<DeltaCommit>{commit});
      CHECK(!isExactPssz<std::vector<DeltaCommit>>(part));
      // the stored row is refused, for the reason the file gives
      const auto row = unhex(form["stored"]);
#ifndef COMPILING_WASM
      CHECK_THROWS_WITH(fromStored(row), Equals(why));
      CHECK_THROWS_WITH(fromStoredWithin(row, 16 * 1024 * 1024), Equals(why));
#endif
      // (its header is one, and its id is the header's: the row is
      // refused where the part is read)
#ifndef COMPILING_WASM
      CHECK_NOTHROW(storedHeader(row));
#endif
      CHECK(storedBlockId(row) == BlockInfo{storedHeader(row)}.blockId);
      // The same row with the commit as it is packed is a stored block
      {
         std::vector<char> good(row.begin(), row.end() - (4 + part.size()));
         std::vector<char> list{4, 0, 0, 0};
         list.insert(list.end(), exact.begin(), exact.end());
         for (int i = 0; i < 4; ++i)
            good.push_back(static_cast<char>(list.size() >> (8 * i)));
         good.insert(good.end(), list.begin(), list.end());
         auto block = fromStored(good);
         REQUIRE(block.deltaCommits);
         CHECK(*block.deltaCommits == std::vector<DeltaCommit>{commit});
      }
   }
}
