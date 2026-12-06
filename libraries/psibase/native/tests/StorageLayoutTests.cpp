// The bytes of the store's layout (psibase/storageLayout.hpp) for one known
// block id. The Rust node's `psinode_storage::layout` has the same test with
// the same hex: the two nodes read each other's stores only while these agree.
//
// The id: block number 7, then 28 bytes of 0xAB.
#include <psibase/storageLayout.hpp>

#include <catch2/catch_test_macros.hpp>

#include <cstdio>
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
static_assert(rootIndex(TopRoot::pendingTransactions) == 4);
static_assert(firstDynamicRoot == 8);
static_assert(static_cast<int>(BlockPart::light) == 0x00);
static_assert(static_cast<int>(BlockPart::objective) == 0x01);
static_assert(static_cast<int>(eventIndex(0)) == 0x10);
static_assert(static_cast<int>(eventIndex(3)) == 0x13);
static_assert(static_cast<int>(eventIndex(15)) == 0x1f);
static_assert(static_cast<int>(BlockPart::blockLog) == 0x20);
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
}
