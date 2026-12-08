// The block header with `trxHash` and `previousDelta`
// (doc/consensus/header-v2.md): the vectors of
// doc/consensus/vectors/block-header-v2.json, which the Rust node makes and
// reads (rust/node/psinode-net/tests/block_header_v2.rs). Each case is a
// header's PSSZ, the bytes its id is the hash of, and the id.

#include <psibase/block.hpp>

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
      CHECK(psio::to_pssz(header) == packed);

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
