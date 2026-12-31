// The text of a hash of 32 bytes: the vectors of
// doc/consensus/vectors/checksum256-text.json, which the Rust library
// (rust/psibase/tests/psio_leaf_types.rs) and the browser host
// (packages/user/Supervisor/ui/src/host/pql.test.ts) read too.

#include <psibase/crypto.hpp>
#include <psibase/schema.hpp>

#include <rapidjson/document.h>
#include <catch2/catch_test_macros.hpp>
#include <psio/json.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_ir.hpp>
#include <psio/pssz_ir_json.hpp>
#include <psio/schema_builder.hpp>

#include <cstdint>
#include <fstream>
#include <iterator>
#include <optional>
#include <span>
#include <string>
#include <vector>

using namespace psibase;
namespace st = psio::schema_types;
namespace ir = psio::pssz_ir;

namespace
{
   struct Hashed
   {
      Checksum256 id;
   };
   PSIO_REFLECT(Hashed, id)

   rapidjson::Document loadVectors()
   {
      std::ifstream in{PSIBASE_CLAIMS_VECTORS_DIR "/checksum256-text.json", std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }

   std::string textOf(const rapidjson::Value& v)
   {
      return {v.GetString(), v.GetStringLength()};
   }

   Checksum256 hashOf(const rapidjson::Value& v)
   {
      Checksum256 hash;
      REQUIRE(v.Size() == hash.size());
      for (rapidjson::SizeType i = 0; i < v.Size(); ++i)
         hash[i] = static_cast<std::uint8_t>(v[i].GetUint());
      return hash;
   }

   std::string quoted(const std::string& text)
   {
      std::string json;
      REQUIRE(psio::encode_json_checked(psio::json{}, text, json).ok());
      return json;
   }

   template <typename Format>
   std::string written(const Checksum256& hash)
   {
      std::string json;
      REQUIRE(psio::encode_json_checked(Format{}, hash, json).ok());
      return json;
   }

   template <typename Format>
   std::optional<Checksum256> read(const std::string& json)
   {
      Checksum256 hash;
      const bool  valid =
          psio::validate_json<Checksum256>(Format{}, std::span<const char>{json}).ok();
      const bool decoded =
          psio::decode_json_checked(Format{}, std::span<const char>{json}, hash).ok();
      CHECK(valid == decoded);
      if (!decoded)
         return std::nullopt;
      return hash;
   }

   std::string writtenAsArray(const Checksum256::Bytes& bytes)
   {
      std::string json;
      REQUIRE(psio::encode_json_checked(psio::ijson{}, bytes, json).ok());
      return json;
   }

   std::optional<Checksum256::Bytes> readAsArray(const std::string& json)
   {
      Checksum256::Bytes bytes{};
      if (!psio::decode_json_checked(psio::ijson{}, std::span<const char>{json}, bytes).ok())
         return std::nullopt;
      return bytes;
   }

   std::vector<char> packed(const Checksum256& hash)
   {
      std::vector<char> bytes;
      REQUIRE(psio::encode_pssz_checked(psio::pssz{}, Hashed{hash}, bytes).ok());
      return bytes;
   }

   template <typename Format>
   std::string writtenBySchema(const Checksum256& hash)
   {
      const auto        schema = psio::SchemaBuilder{}.insert<Hashed>("Hashed").build();
      const st::AnyType root{st::Type{"Hashed"}};
      const auto        handlers = psibase_types();
      const auto        bytes    = packed(hash);
      std::string       json;
      REQUIRE(ir::pssz_to_json(schema, root, Format{}, std::span<const char>{bytes}, json, nullptr,
                               &handlers)
                  .ok());
      return json;
   }

   template <typename Format>
   std::optional<std::vector<char>> readBySchema(const std::string& json)
   {
      const auto        schema = psio::SchemaBuilder{}.insert<Hashed>("Hashed").build();
      const st::AnyType root{st::Type{"Hashed"}};
      const auto        handlers = psibase_types();
      std::vector<char> bytes;
      if (!ir::json_to_pssz(schema, root, Format{}, std::span<const char>{json}, bytes, nullptr,
                            psio::json_parser::automatic, &handlers)
               .ok())
         return std::nullopt;
      return bytes;
   }

   std::string member(const std::string& json)
   {
      return R"({"id":)" + json + "}";
   }
}  // namespace

TEST_CASE("Checksum256 text: every value of the vectors is written and read as the file says")
{
   const auto  doc    = loadVectors();
   const auto& values = doc["values"];
   REQUIRE(values.Size() >= 9);
   std::size_t readInAnotherCase = 0;
   for (const auto& value : values.GetArray())
   {
      const std::string name = textOf(value["name"]);
      INFO(name);
      const Checksum256 hash  = hashOf(value["bytes"]);
      const std::string json  = quoted(textOf(value["text"]));
      const auto        bytes = packed(hash);

      CHECK(written<psio::ijson>(hash) == json);
      CHECK(written<psio::json>(hash) == json);
      CHECK(writtenAsArray(hash) == json);
      CHECK(writtenBySchema<psio::ijson>(hash) == member(json));
      CHECK(writtenBySchema<psio::json>(hash) == member(json));

      std::vector<std::string> reads{textOf(value["text"])};
      for (const auto& other : value["reads"].GetArray())
         reads.push_back(textOf(other));
      readInAnotherCase += reads.size() - 1;
      for (const auto& text : reads)
      {
         INFO(text);
         CHECK(read<psio::ijson>(quoted(text)) == hash);
         CHECK(read<psio::json>(quoted(text)) == hash);
         CHECK(readAsArray(quoted(text)) == std::optional<Checksum256::Bytes>{hash});
         CHECK(readBySchema<psio::ijson>(member(quoted(text))) == bytes);
         CHECK(readBySchema<psio::json>(member(quoted(text))) == bytes);
      }
   }
   CHECK(readInAnotherCase > 0);
}

TEST_CASE("Checksum256 text: every text of the vectors that is no value is refused")
{
   const auto  doc     = loadVectors();
   const auto& refused = doc["refused"];
   REQUIRE(refused.Size() >= 22);
   for (const auto& one : refused.GetArray())
   {
      INFO(textOf(one["name"]));
      const std::string json = quoted(textOf(one["text"]));
      CHECK(!read<psio::ijson>(json));
      CHECK(!read<psio::json>(json));
      CHECK(!readAsArray(json));
      CHECK(!readBySchema<psio::ijson>(member(json)));
      CHECK(!readBySchema<psio::json>(member(json)));
   }
}
