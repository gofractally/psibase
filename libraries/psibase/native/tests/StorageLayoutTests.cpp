// The bytes of the store's layout (psibase/storageLayout.hpp) for one known
// block id. The Rust node's `psinode_storage::layout` has the same test with
// the same hex: the two nodes read each other's stores only while these agree.
//
// The id: block number 7, then 28 bytes of 0xAB.
#include <psibase/storageLayout.hpp>

#include <catch2/catch_test_macros.hpp>

#include <rapidjson/document.h>

#include <cstdio>
#include <fstream>
#include <iterator>
#include <string>
#include <string_view>

using namespace psibase::storage::layout;

namespace
{
   constexpr BlockIdBytes knownId()
   {
      BlockIdBytes id{};
      id[3] = 7;
      for (std::size_t i = 4; i < id.size(); ++i)
         id[i] = 0xAB;
      return id;
   }
   template <std::size_t N>
   std::string hex(const std::array<char, N>& bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       out;
      for (char c : bytes)
      {
         out += digits[static_cast<unsigned char>(c) >> 4];
         out += digits[static_cast<unsigned char>(c) & 15];
      }
      return out;
   }
   const std::string idHex = "00000007" + [] {
      std::string s;
      for (int i = 0; i < 28; ++i)
         s += "ab";
      return s;
   }();
}  // namespace

// The numbers are the format: a change here is a change of what is on disk.
static_assert(rootIndex(TopRoot::forkDb) == 0);
static_assert(rootIndex(TopRoot::nodeLocal) == 1);
static_assert(rootIndex(TopRoot::moduleCache) == 2);
static_assert(rootIndex(TopRoot::headCache) == 3);
static_assert(firstDynamicRoot == 8);
static_assert(static_cast<int>(BlockPart::light) == 0x00);
static_assert(static_cast<int>(BlockPart::objective) == 0x01);
static_assert(static_cast<int>(eventIndex(0)) == 0x10);
static_assert(static_cast<int>(eventIndex(3)) == 0x13);
static_assert(static_cast<int>(eventIndex(15)) == 0x1f);
static_assert(static_cast<int>(BlockPart::blockLog) == 0x20);
static_assert(static_cast<int>(BlockPart::deltaRef) == 0x21);
static_assert(deltaRefSize == 40);
static_assert(blockNumOf(knownId()) == 7);
static_assert(static_cast<int>(LightPart::authCurrent) == 0x00);
static_assert(static_cast<int>(LightPart::authPrevious) == 0x01);
static_assert(static_cast<int>(LightPart::consensus) == 0x02);
static_assert(static_cast<int>(LightPart::header) == 0x03);

TEST_CASE("storage layout: the fork database's keys for a known block id")
{
   const auto id = knownId();
   const struct
   {
      const char* what;
      std::string got;
      std::string expected;
   } rows[] = {
       {"head", hex(headKey), "00"},
       {"blocks begin", hex(blocksBegin), "01"},
       {"blocks end", hex(blocksEnd), "02"},
       {"height 7", hex(heightPrefix(7)), "0100000007"},
       {"height 0x01020304", hex(heightPrefix(0x01020304)), "0101020304"},
       {"block", hex(blockPrefix(id)), "01" + idHex},
       {"light", hex(blockPartKey(id, BlockPart::light)), "01" + idHex + "00"},
       {"objective", hex(blockPartKey(id, BlockPart::objective)), "01" + idHex + "01"},
       {"event index 0", hex(blockPartKey(id, eventIndex(0))), "01" + idHex + "10"},
       {"event index 3", hex(blockPartKey(id, eventIndex(3))), "01" + idHex + "13"},
       {"block log", hex(blockPartKey(id, BlockPart::blockLog)), "01" + idHex + "20"},
       {"delta reference", hex(blockPartKey(id, BlockPart::deltaRef)), "01" + idHex + "21"},
       {"light: auth current", hex(lightPrefix(LightPart::authCurrent)), "00"},
       {"light: auth previous", hex(lightPrefix(LightPart::authPrevious)), "01"},
       {"light: consensus", hex(lightPrefix(LightPart::consensus)), "02"},
       {"light: header", hex(lightPrefix(LightPart::header)), "03"},
   };
   for (const auto& row : rows)
   {
      std::printf("%-22s %s\n", row.what, row.got.c_str());
      CHECK(row.got == row.expected);
   }
   // every part of the block is inside the block's prefix and the height's,
   // and the parts are in the order light, objective, indexes, block log
   const auto             light = blockPartKey(id, BlockPart::light);
   const std::string_view l{light.data(), light.size()};
   const auto             prefix = blockPrefix(id);
   const auto             height = heightPrefix(blockNumOf(id));
   CHECK(l.starts_with(std::string_view{prefix.data(), prefix.size()}));
   CHECK(l.starts_with(std::string_view{height.data(), height.size()}));
   CHECK(hex(blockPartKey(id, BlockPart::light)) < hex(blockPartKey(id, BlockPart::objective)));
   CHECK(hex(blockPartKey(id, BlockPart::objective)) < hex(blockPartKey(id, eventIndex(0))));
   CHECK(hex(blockPartKey(id, eventIndex(15))) < hex(blockPartKey(id, BlockPart::blockLog)));
   CHECK(hex(blockPartKey(id, BlockPart::blockLog)) < hex(blockPartKey(id, BlockPart::deltaRef)));
}

// The reference of a block's state delta, and every key of the fork database
// of a store loaded from a snapshot (doc/consensus/state-deltas.md, sections
// 6 and 6a). The file is the Rust node's sample of such a store.
TEST_CASE("storage layout: the reference of a block's state delta, as state-delta-reference.json has it")
{
   std::ifstream in{PSIBASE_STATE_DELTA_REFERENCE_VECTORS, std::ios::binary};
   REQUIRE(in.good());
   std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
   rapidjson::Document doc;
   doc.Parse(text.data(), text.size());
   REQUIRE(!doc.HasParseError());
   auto str = [](const rapidjson::Value& v) { return std::string{v.GetString(), v.GetStringLength()}; };
   auto id32 = [&](const rapidjson::Value& v)
   {
      const auto text = str(v);
      REQUIRE(text.size() == 64);
      std::array<std::uint8_t, 32> id{};
      auto digit = [](char c) { return c <= '9' ? c - '0' : c - 'a' + 10; };
      for (std::size_t i = 0; i < id.size(); ++i)
         id[i] = static_cast<std::uint8_t>(digit(text[2 * i]) << 4 | digit(text[2 * i + 1]));
      return id;
   };
   const BlockIdBytes head    = id32(doc["head"]);
   const DeltaIdBytes deltaId = id32(doc["headDelta"]["id"]);
   const auto         size    = doc["headDelta"]["size"].GetUint64();

   // the key and the value: the id, then the size as a little-endian u64
   const auto value = deltaRefValue(deltaId, size);
   CHECK(hex(blockPartKey(head, BlockPart::deltaRef)) == str(doc["referenceKey"]));
   CHECK(hex(value) == str(doc["referenceValue"]));
   // (331 bytes: 0x014b)
   CHECK(size == 331);
   CHECK(hex(value) == str(doc["headDelta"]["id"]) + "4b01000000000000");
   CHECK(deltaRefSizeOf(value) == size);
   CHECK(deltaRefSizeOf(deltaRefValue(deltaId, 0x0102030405060708ull)) == 0x0102030405060708ull);
   CHECK(hex(deltaRefValue(deltaId, 0x0102030405060708ull)).substr(64) == "0807060504030201");

   // A store after a snapshot load: the head, the three trees of the head's
   // entry, the reference, and the store's format key. Nothing else.
   const std::string headHex = str(doc["head"]);
   const struct
   {
      std::string key;
      std::string value;
   } expected[] = {
       {hex(headKey), headHex},
       {hex(blockPartKey(head, BlockPart::light)), "tree"},
       {hex(blockPartKey(head, BlockPart::objective)), "tree"},
       {hex(blockPartKey(head, eventIndex(0))), "tree"},
       {hex(blockPartKey(head, BlockPart::deltaRef)), hex(value)},
       // (the store's own key, which the store writes: psitriStorage.cpp.
       // ff, "psibase-storage-format" -> "psibase.psitri.big.manifest.v2\n")
       {"ff707369626173652d73746f726167652d666f726d6174",
        "707369626173652e7073697472692e6269672e6d616e69666573742e76320a"},
   };
   const auto& store = doc["forkDatabase"].GetArray();
   REQUIRE(store.Size() == std::size(expected));
   std::string previous;
   for (rapidjson::SizeType i = 0; i < store.Size(); ++i)
   {
      INFO(str(store[i]["is"]));
      CHECK(str(store[i]["key"]) == expected[i].key);
      CHECK(str(store[i]["value"]) == expected[i].value);
      // in key order
      CHECK(previous < str(store[i]["key"]));
      previous = str(store[i]["key"]);
   }
   // The entry of the same block on a node that ran it: the same four keys
   const auto& ran = doc["sameOnANodeThatRanTheBlock"].GetArray();
   REQUIRE(ran.Size() == 4);
   for (rapidjson::SizeType i = 0; i < ran.Size(); ++i)
   {
      CHECK(str(ran[i]["key"]) == expected[i + 1].key);
      CHECK(str(ran[i]["value"]) == expected[i + 1].value);
   }
   // part 20 is reserved and is in neither
   for (const auto& row : store)
      CHECK(str(row["key"]) != hex(blockPartKey(head, BlockPart::blockLog)));
}
