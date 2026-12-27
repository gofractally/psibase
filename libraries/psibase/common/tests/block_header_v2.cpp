// The block header with `trxHash` and `previousDelta`
// (doc/consensus/header-v2.md): the vectors of
// doc/consensus/vectors/block-header-v2.json, which the Rust node makes and
// reads (rust/node/psinode-net/tests/block_header_v2.rs). Each case is a
// header's PSSZ, the bytes its id is the hash of, and the id.
//
// Built for wasm too (psibase-common-tests under the build's tester). There
// a refusal ends the program instead of throwing, so the lines that expect
// one are the native build's alone (#ifndef COMPILING_WASM).

#include <psibase/block.hpp>
#include <psibase/nativeTables.hpp>

#include <catch2/catch_test_macros.hpp>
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
      std::ifstream in{PSIBASE_BLOCK_HEADER_V2_VECTORS, std::ios::binary};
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
}  // namespace

TEST_CASE("block header v2: the vectors", "[block][header-v2]")
{
   auto        doc   = loadVectors();
   const auto& cases = doc["cases"];
   REQUIRE(cases.IsArray());
   REQUIRE(cases.Size() == 7);
   for (const auto& c : cases.GetArray())
   {
      std::string name{c["name"].GetString()};
      INFO("case " << name);
      const auto packed = unhex(c["header"]);
      const auto hashed = unhex(c["hashed"]);
      const auto id     = checksum(c["id"]);

      // The bytes are a header, and the header packs to the bytes
      REQUIRE(psio::validate_pssz<BlockHeader>(std::span<const char>{packed}).ok());
      auto header = psio::from_pssz<BlockHeader>(std::span<const char>{packed});
      CHECK(header.blockNum == c["blockNum"].GetUint());
      CHECK(header.newConsensus.has_value() == c["hasNewConsensus"].GetBool());
      CHECK(header.authCode.has_value() == c["hasAuthCode"].GetBool());
      CHECK(header.previousDelta.has_value() == c["hasPreviousDelta"].GetBool());
      CHECK_FALSE(header.deploymentRoot.has_value());
      CHECK(psio::to_pssz(header) == packed);

      // The members as the file names them. Bytes that only go round do not
      // show two members of one size changing places, and with the time in
      // 32 bits it has three neighbours of its size (blockNum, term,
      // commitNum), as the three hashes after them always had each other.
      const auto& members = c["members"];
      CHECK(header.previous == checksum(members["previous"]));
      CHECK(secondsOf(header.time) == members["timeSeconds"].GetInt64());
      CHECK(header.producer.str() == members["producer"].GetString());
      CHECK(header.term == members["term"].GetUint());
      CHECK(header.commitNum == members["commitNum"].GetUint());
      CHECK(header.consensusState == checksum(members["consensusState"]));
      CHECK(header.trxHash == checksum(members["trxHash"]));
      CHECK(header.eventMerkleRoot == checksum(members["eventMerkleRoot"]));

      // The id of the header, as every part of the node makes it
      CHECK(BlockInfo{header}.blockId == id);

      // The bytes hashed and the id, from the packed bytes alone
      CHECK(headerWithoutAuthCode(packed) == hashed);
      CHECK(packedHeaderBlockNum(packed) == header.blockNum);
      CHECK(packedHeaderBlockId(packed) == id);
      // ... which are themselves a header, with the same id, and are what
      // packing the header with the member absent gives
      CHECK(headerWithoutAuthCode(hashed) == hashed);
      CHECK(packedHeaderBlockId(hashed) == id);
      auto without = header;
      without.authCode.reset();
      CHECK(psio::to_pssz(without) == hashed);
   }
}

TEST_CASE("block header v2: deployment roots are signed", "[block][header-v2]")
{
   auto        doc   = loadVectors();
   const auto& cases = doc["deploymentCases"];
   REQUIRE(cases.IsArray());
   REQUIRE(cases.Size() == 4);
   for (const auto& c : cases.GetArray())
   {
      INFO("case " << c["name"].GetString());
      const auto packed = unhex(c["header"]);
      const auto hashed = unhex(c["hashed"]);
      const auto id     = checksum(c["id"]);
      auto header = psio::from_pssz<BlockHeader>(std::span<const char>{packed});
      CHECK(header.deploymentRoot == checksum(c["deploymentRoot"]));
      CHECK(psio::to_pssz(header) == packed);
      CHECK(headerWithoutAuthCode(packed) == hashed);
      CHECK(packedHeaderBlockId(packed) == id);
      CHECK(packedHeaderBlockId(hashed) == id);
      CHECK(BlockInfo{header}.blockId == id);
      header.deploymentRoot.reset();
      CHECK(BlockInfo{header}.blockId != id);
#ifndef COMPILING_WASM
      CHECK_THROWS(headerWithoutAuthCode(std::span<const char>{packed}.first(packed.size() - 1)));
#endif
   }
}

#ifndef COMPILING_WASM
TEST_CASE("block header v2: bytes that are not a header are refused", "[block][header-v2]")
{
   auto        doc    = loadVectors();
   const auto  packed = unhex(doc["cases"][6]["header"]);  // all three members
   // Cut anywhere, it is not a header
   for (std::size_t size : {std::size_t{0}, std::size_t{3}, std::size_t{100}, packed.size() - 1})
   {
      std::span<const char> cut{packed.data(), size};
      CHECK_THROWS(headerWithoutAuthCode(cut));
   }
   // Nor with bytes after its end
   auto longer = packed;
   longer.push_back(0);
   CHECK_THROWS(headerWithoutAuthCode(longer));
}
#endif

// The head of a status row is found where the packing puts it, and its
// id is of the header's bytes as the row has them (P of
// doc/consensus/header-v2.md). The twin of
// the_head_of_a_packed_status_row in rust/psibase/src/block_id.rs.
TEST_CASE("block header v2: the head of a packed status row", "[block][header-v2][status-head]")
{
   auto bytesOf = [](std::span<const char> span) { return std::vector<char>(span.begin(), span.end()); };
   auto le32    = [](std::uint32_t value)
   {
      std::vector<char> out(4);
      for (int i = 0; i < 4; ++i)
         out[i] = static_cast<char>(value >> (8 * i));
      return out;
   };
   auto at = [](const std::vector<char>& bytes, std::size_t n)
   {
      std::uint32_t value = 0;
      for (int i = 0; i < 4; ++i)
         value |= static_cast<std::uint32_t>(static_cast<unsigned char>(bytes.at(n + i))) << (8 * i);
      return static_cast<std::size_t>(value);
   };
   auto append = [](std::vector<char>& to, const std::vector<char>& from, std::size_t begin,
                    std::size_t end)
   { to.insert(to.end(), from.begin() + begin, from.begin() + end); };

   BlockHeader header;
   header.blockNum = 35;
   header.previous.fill(7);
   header.newConsensus.emplace();
   header.authCode.emplace();
   const auto id = BlockInfo{header}.blockId;
   StatusRow  row;
   row.chainId.fill(3);
   row.current = header;
   row.head    = BlockInfo{header};
   REQUIRE(row.head->blockId == id);
   const auto packed = psio::to_pssz(row);
   const auto plain  = psio::to_pssz(header);
   {
      const auto head = packedStatusHead(packed);
      REQUIRE(head.has_value());
      CHECK(bytesOf(head->header) == plain);
      CHECK(head->blockId == id);
      CHECK(packedHeaderBlockId(head->header) == id);
   }
   {
      auto none = row;
      none.head.reset();
      CHECK(!packedStatusHead(psio::to_pssz(none)).has_value());
   }
#ifndef COMPILING_WASM
   // (cut anywhere, it is a head, no head or a refusal: nothing outside
   // the bytes is read)
   for (std::size_t cut = 0; cut < packed.size(); ++cut)
   {
      const std::vector<char> shorter(packed.begin(), packed.begin() + cut);
      try
      {
         if (auto head = packedStatusHead(shorter))
         {
            const auto* begin = shorter.data();
            const auto* end   = shorter.data() + shorter.size();
            CHECK((head->header.data() >= begin && head->header.data() + head->header.size() <= end));
         }
      }
      catch (std::exception& e)
      {
         CHECK(std::string(e.what()) == "the bytes are not those of a status row");
      }
   }
#endif

   // P: the id is of the header's bytes as the row has them. A row whose
   // head's header has four more places, each holding nothing, reads
   // (with a reader that skips) as the same header, and that header
   // packed again has the id the row gives; what the row holds is not a
   // header's bytes.
   REQUIRE(at(plain, 0) == 152 + 8);  // two places after the fixed members
   std::vector<char> longer = le32(152 + 8 + 16);
   append(longer, plain, 4, 4 + 152);
   for (std::size_t place = 0; place < 2; ++place)
   {
      const auto shifted = le32(static_cast<std::uint32_t>(at(plain, 4 + 152 + 4 * place) + 16));
      longer.insert(longer.end(), shifted.begin(), shifted.end());
   }
   for (int i = 0; i < 4; ++i)
   {
      const auto end = le32(static_cast<std::uint32_t>(plain.size() - 4 + 16));
      longer.insert(longer.end(), end.begin(), end.end());
   }
   append(longer, plain, 4 + 152 + 8, plain.size());
   const auto        head      = 4 + at(packed, 4 + 36);
   const auto        consensus = 4 + at(packed, 4 + 40);
   std::vector<char> other(packed.begin(), packed.begin() + 4 + 40);
   {
      const auto moved = le32(static_cast<std::uint32_t>(consensus - 4 + 16));
      other.insert(other.end(), moved.begin(), moved.end());
   }
   append(other, packed, 4 + 44, head + 4 + 36);
   other.insert(other.end(), longer.begin(), longer.end());
   append(other, packed, consensus, packed.size());

   // (a reader that skips reads it)
   REQUIRE(psio::validate_pssz<StatusRow>(std::span<const char>{other}).ok());
   const auto read = psio::from_pssz<StatusRow>(psio::trusted{std::span<const char>{other}});
   REQUIRE(read.head.has_value());
   CHECK(psio::to_pssz(read.head->header) == plain);
   // (packed again, the header has the id the row gives)
   CHECK(BlockInfo{read.head->header}.blockId == read.head->blockId);
   const auto found = packedStatusHead(other);
   REQUIRE(found.has_value());
   CHECK(bytesOf(found->header) == longer);
   CHECK(found->blockId == id);
#ifndef COMPILING_WASM
   // (the bytes the row holds are no header's, L3, and have no id)
   CHECK_THROWS(packedHeaderBlockId(found->header));
#endif
   // What the strict reader of a row a block writes says of such a row
   // (the write check of the status row, and of a delta's record of it)
   CHECK(!psio::validate_strict<StatusRow>(psio::pssz{}, std::span<const char>{other}).ok());
   CHECK(psio::validate_strict<StatusRow>(psio::pssz{}, std::span<const char>{packed}).ok());
}
