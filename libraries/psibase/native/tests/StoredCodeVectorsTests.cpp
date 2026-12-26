// doc/consensus/vectors/stored-code.json: what stored code is
// (doc/consensus/claims.md, section 5), as cases both nodes run. The Rust
// node and the Rust library read the same file
// (rust/psibase/tests/claims_vectors.rs,
// rust/node/psinode-native/tests/native_functions.rs,
// rust/psibase_code_c/tests/c_interface.rs); this holds the C++ node's
// functions to it:
//
//   streams   which bytes are one stream, and what comes out of it
//             (inflatedSizeOfHeaderCode, storedCodeModule)
//   stated    a stream held to the size stated for it, and the text of
//             each refusal (storedCodeModule)
//   rows      a row of code as it reaches the store with a state delta:
//             form, hash, key, then the stream (verifyNativeRowOfDelta)
//   counted   what a row of code counts in the storage of a transaction,
//             and that nothing is counted when it goes (storedRowCost,
//             countedChange)
//
// Where the C++ answer differs from the file, the C++ is wrong.

#include <psibase/Failure.hpp>
#include <psibase/NativeFunctions.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/storedCode.hpp>

#include <catch2/catch_test_macros.hpp>

#include <psio/key.hpp>
#include <psio/pssz.hpp>
#include <rapidjson/document.h>

#include <cstdint>
#include <fstream>
#include <iterator>
#include <optional>
#include <set>
#include <span>
#include <string>
#include <string_view>
#include <vector>

using namespace psibase;

namespace
{
   using Json = rapidjson::Value;

   rapidjson::Document load()
   {
      const std::string path = PSIBASE_STORED_CODE_VECTORS;
      INFO(path);
      std::ifstream in{path, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      REQUIRE(doc.IsObject());
      return doc;
   }

   const Json& member(const Json& object, const char* name)
   {
      REQUIRE(object.IsObject());
      INFO(name);
      REQUIRE(object.HasMember(name));
      return object[name];
   }

   std::string text(const Json& v)
   {
      REQUIRE(v.IsString());
      return {v.GetString(), v.GetStringLength()};
   }

   // Lower-case hex, an even number of digits, and nothing else
   std::vector<std::uint8_t> unhex(const Json& v)
   {
      const auto s = text(v);
      REQUIRE(s.size() % 2 == 0);
      auto nibble = [](char ch) -> unsigned
      {
         const bool digit = (ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f');
         REQUIRE(digit);
         return ch <= '9' ? ch - '0' : ch - 'a' + 10;
      };
      std::vector<std::uint8_t> result;
      for (std::size_t i = 0; i + 1 < s.size(); i += 2)
         result.push_back(static_cast<std::uint8_t>(nibble(s[i]) * 16 + nibble(s[i + 1])));
      return result;
   }

   std::string hex(std::span<const std::uint8_t> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       result;
      for (auto b : bytes)
      {
         result.push_back(digits[b >> 4]);
         result.push_back(digits[b & 15]);
      }
      return result;
   }

   std::span<const char> chars(const std::vector<std::uint8_t>& bytes)
   {
      return {reinterpret_cast<const char*>(bytes.data()), bytes.size()};
   }

   bool accepted(const Json& c)
   {
      const auto outcome = text(member(c, "outcome"));
      REQUIRE((outcome == "accepted" || outcome == "refused"));
      return outcome == "accepted";
   }

   // What a call refuses with, and the node's cause for it (none: the
   // call did not refuse)
   struct Refusal
   {
      std::string          text;
      std::optional<Cause> cause;
   };
   template <typename F>
   std::optional<Refusal> refusalOf(F&& f)
   {
      try
      {
         f();
      }
      catch (const Failure& e)
      {
         return Refusal{e.what(), e.cause};
      }
      catch (const std::exception& e)
      {
         return Refusal{e.what(), std::nullopt};
      }
      return std::nullopt;
   }

   const std::set<std::string> streamTexts = {
       "the code does not inflate to the size stated for it",
       "the code is not one complete Brotli stream",
       "bytes follow the end of the code's Brotli stream",
       "the code states a size above the limit for a module",
   };
   // What the reading of a header's code can say: no size is stated, so
   // none can be wrong; the limit is met while the stream is read.
   const std::set<std::string> headerTexts = {
       "the code is not one complete Brotli stream",
       "bytes follow the end of the code's Brotli stream",
       "the code inflates to more than the limit",
   };
}  // namespace

TEST_CASE("stored code: the limit for a module is the file's")
{
   const auto file = load();
   REQUIRE(member(file, "limit").IsUint());
   CHECK(maxInflatedCode == member(file, "limit").GetUint());
}

TEST_CASE("stored code: which bytes are one stream, and what comes out of it")
{
   const auto  file  = load();
   const auto& cases = member(file, "streams");
   REQUIRE(cases.IsArray());
   REQUIRE(cases.Size() == 27);
   unsigned taken = 0, refused = 0;
   for (const auto& c : cases.GetArray())
   {
      INFO(text(member(c, "name")));
      const auto code = unhex(member(c, "code"));
      if (accepted(c))
      {
         ++taken;
         const auto size = member(c, "inflatedSize").GetUint();
         // as a header's code is read: no size is stated
         std::uint32_t read = ~std::uint32_t{0};
         const auto    no   = refusalOf([&] { read = inflatedSizeOfHeaderCode(code); });
         REQUIRE(!no);
         CHECK(read == size);
         // as a row's code is read: held to the size
         std::vector<std::uint8_t> module;
         REQUIRE(!refusalOf([&] { module = storedCodeModule(code, size); }));
         CHECK(module.size() == size);
         const auto hash = sha256(module.data(), module.size());
         CHECK(hex({hash.data(), hash.size()}) == text(member(c, "inflatedHash")));
      }
      else
      {
         ++refused;
         const auto no = refusalOf([&] { inflatedSizeOfHeaderCode(code); });
         REQUIRE(no.has_value());
         // "Wrong code: " and one of the texts of a header's code
         REQUIRE(no->text.starts_with("Wrong code: "));
         CHECK(headerTexts.contains(no->text.substr(12)));
         // and under no size at all is it a row's code
         for (std::uint32_t size : {std::uint32_t{0}, std::uint32_t{16}, std::uint32_t{41}})
            CHECK(refusalOf([&] { storedCodeModule(code, size); }).has_value());
      }
   }
   // both outcomes are in the file
   CHECK(taken >= 10);
   CHECK(refused >= 10);
}

TEST_CASE("stored code: a stream is held to the size stated for it")
{
   const auto  file  = load();
   const auto& cases = member(file, "stated");
   REQUIRE(cases.IsArray());
   REQUIRE(cases.Size() == 22);
   std::set<std::string> texts;
   for (const auto& c : cases.GetArray())
   {
      INFO(text(member(c, "name")));
      const auto          code = unhex(member(c, "code"));
      const std::uint32_t size = member(c, "inflatedSize").GetUint();
      std::vector<std::uint8_t> module;
      const auto no = refusalOf([&] { module = storedCodeModule(code, size); });
      if (accepted(c))
      {
         REQUIRE(!no);
         CHECK(module.size() == size);
      }
      else
      {
         REQUIRE(no.has_value());
         CHECK(no->text == text(member(c, "why")));
         // a refusal of code, as the Rust node gives it
         CHECK(no->cause == std::optional{Cause::code});
         texts.insert(no->text);
      }
   }
   // every text a stream is refused with is in the file
   CHECK(texts == streamTexts);
}

TEST_CASE("stored code: a row of code is held to its form, hash, key and stream, in that order")
{
   const auto  file  = load();
   const auto& cases = member(file, "rows");
   REQUIRE(cases.IsArray());
   REQUIRE(cases.Size() == 9);
   std::set<std::string> texts;
   for (const auto& c : cases.GetArray())
   {
      INFO(text(member(c, "name")));
      const auto key   = unhex(member(c, "key"));
      const auto value = unhex(member(c, "value"));
      const auto no    = refusalOf([&] { verifyNativeRowOfDelta(chars(key), chars(value)); });
      if (accepted(c))
         CHECK(!no);
      else
      {
         REQUIRE(no.has_value());
         CHECK(no->text == text(member(c, "why")));
         texts.insert(no->text);
      }
   }
   // form, hash, key, the limit and the stream
   CHECK(texts.size() == 5);
}

TEST_CASE("stored code: the file's row is the row of its setCode")
{
   const auto  file = load();
   const auto& set  = member(file, "setCode");
   const auto& row  = member(file, "row");
   const auto  code = unhex(member(set, "code"));
   const CodeByHashRow made{.codeHash     = sha256(code.data(), code.size()),
                            .vmType       = static_cast<std::uint8_t>(member(row, "vmType").GetUint()),
                            .vmVersion    = static_cast<std::uint8_t>(member(row, "vmVersion").GetUint()),
                            .inflatedSize = member(set, "inflatedSize").GetUint(),
                            .code         = code};
   const auto key   = psio::to_key(made.key());
   const auto value = psio::to_pssz(made);
   CHECK(hex({reinterpret_cast<const std::uint8_t*>(key.data()), key.size()}) ==
         text(member(row, "key")));
   CHECK(hex({reinterpret_cast<const std::uint8_t*>(value.data()), value.size()}) ==
         text(member(row, "value")));
   // and the node takes it
   CHECK(!refusalOf([&] { verifyNativeRowOfDelta(key, value); }));
}

TEST_CASE("stored code: a row of code is counted when it is written and never when it goes")
{
   const auto  file  = load();
   const auto& cases = member(file, "counted");
   REQUIRE(cases.IsArray());
   REQUIRE(cases.Size() == 13);
   for (const auto& c : cases.GetArray())
   {
      INFO(text(member(c, "name")));
      // (a case without code is of any stream short enough that 4 times
      // the size is the larger: the count does not read the stream)
      const auto code = c.HasMember("code") ? unhex(c["code"]) : std::vector<std::uint8_t>{0x06};
      const CodeByHashRow row{.codeHash     = sha256(code.data(), code.size()),
                              .vmType       = 0,
                              .vmVersion    = 1,
                              .inflatedSize = member(c, "inflatedSize").GetUint(),
                              .code         = code};
      const auto key   = psio::to_key(row.key());
      const auto value = psio::to_pssz(row);
      CHECK(key.size() == member(c, "keyLen").GetUint());
      if (c.HasMember("valueLen"))
         CHECK(value.size() == c["valueLen"].GetUint());
      const std::uint64_t counted = member(c, "counted").GetUint64();
      const std::span<const char>                k{key.data(), key.size()};
      const std::optional<std::span<const char>> v{std::span<const char>{value.data(), value.size()}};
      CHECK(storedRowCost(DbId::native, k, *v) == counted);
      // written where there was none
      auto change = countedChange(DbId::native, k, std::nullopt, v);
      CHECK(change.added == counted);
      CHECK(change.removed == 0);
      // removed
      change = countedChange(DbId::native, k, v, std::nullopt);
      CHECK(change.added == 0);
      CHECK(change.removed == member(c, "removed").GetUint64());
      // the same again
      change = countedChange(DbId::native, k, v, v);
      CHECK(change.added == 0);
      CHECK(change.removed == 0);
      // The same key bytes in a service's database are no row of code:
      // counted by key and value, both ways.
      const auto plain = storageCost(key.size(), value.size());
      CHECK(storedRowCost(DbId::service, k, *v) == plain);
      change = countedChange(DbId::service, k, v, std::nullopt);
      CHECK(change.added == 0);
      CHECK(change.removed == plain);
   }
}

TEST_CASE("stored code: a module compressed here is code that inflates to the module")
{
   std::vector<char> module(70'000);
   for (std::size_t i = 0; i < module.size(); ++i)
      module[i] = static_cast<char>((i * 31 + i / 251) & 0xff);
   const auto u8 = [](const std::vector<char>& bytes)
   {
      return std::span<const std::uint8_t>{reinterpret_cast<const std::uint8_t*>(bytes.data()),
                                           bytes.size()};
   };
   for (bool quick : {true, false})
   {
      INFO("quick " << quick);
      const auto stated = compressCode(module, quick);
      CHECK(stated.inflatedSize == module.size());
      const auto back = storedCodeModule(u8(stated.code), stated.inflatedSize);
      CHECK(std::vector<char>(back.begin(), back.end()) == module);
      CHECK(inflatedSizeOfHeaderCode(u8(stated.code)) == module.size());
   }
   // not compressed: the same module from other bytes
   const auto plain = notCompressed(module);
   const auto back  = storedCodeModule(u8(plain.code), plain.inflatedSize);
   CHECK(std::vector<char>(back.begin(), back.end()) == module);
   // the helper for a row made where it is used
   const auto row = codeRowOfModule(module, 0, 1);
   CHECK(row.inflatedSize == module.size());
   CHECK(row.codeHash == sha256(row.code.data(), row.code.size()));
   const auto rowKey   = psio::to_key(row.key());
   const auto rowValue = psio::to_pssz(row);
   CHECK(!refusalOf([&] { verifyNativeRowOfDelta(rowKey, rowValue); }));
}
