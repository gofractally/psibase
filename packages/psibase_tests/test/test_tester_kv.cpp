// The database calls of the host API in a test module.
//
// A test module has no node under it: what the SDK asks of `psibase::raw`
// is answered by the tester library from the tester's own functions
// (libraries/psibase/tester/src/chain_polyfill.cpp). What they answer has
// to be what a node answers a service (doc/consensus/host-api.md), since
// the SDK's tables and searches are written against that.
//
// No service runs and no package is read: the chain is not booted, and no
// block is started (a tester refuses a test module's write to the service
// database while a block is being built).

#include <catch2/catch_all.hpp>
#include <psibase/tester.hpp>

#include <algorithm>
#include <cstdint>
#include <cstring>
#include <span>
#include <string>
#include <string_view>
#include <vector>

using namespace psibase;

namespace
{
   std::span<const char> bytes(std::string_view text)
   {
      return {text.data(), text.size()};
   }
   std::string text(std::span<const char> bytes)
   {
      return {bytes.begin(), bytes.end()};
   }
   KvHandle open(std::string_view prefix)
   {
      return raw::kvOpen(DbId::service, prefix.data(), prefix.size(), KvMode::readWrite);
   }
   // The keys of a result, joined
   std::string keys(const ScanResultView& found)
   {
      std::string result;
      for (std::uint32_t i = 0; i < found.size(); ++i)
         result += (i ? "," : "") + text(found.key(i));
      return result;
   }
}  // namespace

TEST_CASE("tester: kvPut answers what was there and writes by its flags", "[tester-kv]")
{
   TestChain t;
   auto db = open("tk/");

   CHECK(kvPutRaw(db, bytes("a"), bytes("one")).absent());
   CHECK(kvPutRaw(db, bytes("a"), bytes("three")).answer == 3);
   CHECK(text(*kvGetRaw(db, bytes("a"))) == "three");

   // Insert only: nothing is written where a row is
   CHECK(kvPutRaw(db, bytes("a"), bytes("x"), putInsertOnly).answer == 5);
   CHECK(text(*kvGetRaw(db, bytes("a"))) == "three");
   CHECK(kvPutRaw(db, bytes("b"), bytes("new"), putInsertOnly).absent());
   CHECK(text(*kvGetRaw(db, bytes("b"))) == "new");

   // Update only: nothing is written where no row is
   CHECK(kvPutRaw(db, bytes("c"), bytes("x"), putUpdateOnly).absent());
   CHECK(!kvGetRaw(db, bytes("c")).has_value());
   CHECK(kvPutRaw(db, bytes("b"), bytes("newer"), putUpdateOnly).answer == 3);
   CHECK(text(*kvGetRaw(db, bytes("b"))) == "newer");

   // A value of no bytes is a row
   CHECK(kvPutRaw(db, bytes("e"), bytes("")).absent());
   CHECK(kvPutRaw(db, bytes("e"), bytes("")).answer == 0);
   CHECK(kvGetSizeRaw(db, bytes("e")) == 0u);

   kvRemoveRaw(db, bytes("a"));
   CHECK(!kvGetRaw(db, bytes("a")).has_value());
   CHECK(kvPutRaw(db, bytes("a"), bytes("again")).absent());
   raw::kvClose(db);
}

TEST_CASE("tester: kvGet writes from an offset into the room given", "[tester-kv]")
{
   TestChain t;
   auto db = open("tk/");
   kvPutRaw(db, bytes("k"), bytes("0123456789"));

   char dest[8];
   auto read = [&](std::int32_t room, std::uint32_t offset)
   {
      std::memset(dest, '.', sizeof(dest));
      auto size = raw::kvGet(db, "k", 1, dest, room, offset);
      return std::to_string(size) + ":" + std::string(dest, sizeof(dest));
   };
   CHECK(read(8, 0) == "10:01234567");
   CHECK(read(4, 0) == "10:0123....");
   CHECK(read(8, 6) == "10:6789....");
   CHECK(read(2, 9) == "10:9.......");
   // At or beyond the size: the size, and no byte
   CHECK(read(8, 10) == "10:........");
   CHECK(read(8, 0xffff'ffffu) == "10:........");
   CHECK(raw::kvGet(db, "n", 1, dest, 8, 0) == -1);
   CHECK(kvGetSizeRaw(db, bytes("k")) == 10u);
   CHECK(!kvGetSizeRaw(db, bytes("n")).has_value());

   // Longer than the SDK's answer buffer: two reads, and the key may be
   // one the last search left in that buffer
   std::vector<char> large(3 * internal::answerRoom().size() + 5);
   for (std::size_t i = 0; i < large.size(); ++i)
      large[i] = static_cast<char>(7 * i + (i >> 8));
   kvPutRaw(db, bytes("large"), large);
   CHECK(kvGetRaw(db, bytes("large")) == large);
   auto found = kvGreaterEqualRow(db, bytes("l"), 1, 0);
   REQUIRE(found.has_value());
   CHECK(text(found->key) == "large");
   CHECK(found->valueSize == large.size());
   REQUIRE(internal::inAnswerRoom(found->key.data()));
   CHECK(kvGetRaw(db, found->key) == large);
   raw::kvClose(db);
}

TEST_CASE("tester: kvScan returns the rows of a range under the handle", "[tester-kv]")
{
   TestChain t;
   // Rows around the handle's own, which no scan of it may return
   auto before = open("tj/");
   auto after  = open("tl/");
   kvPutRaw(before, bytes("z"), bytes("before"));
   kvPutRaw(after, bytes(""), bytes("after"));
   auto db = open("tk/");
   for (std::string_view key : {"a1", "a2", "a3", "a4", "a5", "b1"})
      kvPutRaw(db, bytes(key), bytes(std::string("value of ") + std::string(key)));

   const std::uint32_t all = 0xffff'ffffu;
   {
      auto found = kvScanRaw(db, {}, {}, 0, 64, all);
      CHECK(keys(found) == "a1,a2,a3,a4,a5,b1");
      CHECK(!found.more());
      CHECK(found.need() == 0);
      REQUIRE(found.hasValues());
      CHECK(text(found.value(0)) == "value of a1");
      CHECK(text(found.value(5)) == "value of b1");
      CHECK(found.valueSize(5) == 11);
   }
   {
      // Reverse: the same rows, last first
      auto found = kvScanRaw(db, {}, {}, scanReverse, 64, all);
      CHECK(keys(found) == "b1,a5,a4,a3,a2,a1");
      CHECK(!found.more());
   }
   {
      // The bounds: lower included, upper not, unless the flags say so
      CHECK(keys(kvScanRaw(db, bytes("a2"), bytes("a4"), 0, 64, 0)) == "a2,a3");
      CHECK(keys(kvScanRaw(db, bytes("a2"), bytes("a4"), scanLowerExcluded, 64, 0)) == "a3");
      CHECK(keys(kvScanRaw(db, bytes("a2"), bytes("a4"), scanUpperIncluded, 64, 0)) == "a2,a3,a4");
      CHECK(keys(kvScanRaw(db, bytes("a2"), bytes("a4"), scanReverse, 64, 0)) == "a3,a2");
      CHECK(keys(kvScanRaw(db, bytes("a2"), bytes("a4"),
                           scanReverse | scanLowerExcluded | scanUpperIncluded, 64, 0)) == "a4,a3");
      // Bounds that are no keys of the table
      CHECK(keys(kvScanRaw(db, bytes("a25"), bytes("a45"), 0, 64, 0)) == "a3,a4");
      CHECK(keys(kvScanRaw(db, bytes("c"), {}, 0, 64, 0)) == "");
      CHECK(keys(kvScanRaw(db, bytes("a4"), bytes("a2"), 0, 64, 0)) == "");
   }
   {
      // Keys only: no values, and each value's true size
      auto found = kvScanRaw(db, {}, {}, 0, 64, 0);
      CHECK(!found.hasValues());
      CHECK(found.valueSize(0) == 11);
      CHECK(found.bytes().size() == 17 + 6 * (4 + 2 + 2));
   }
   {
      // The caller's cut of each value
      auto found = kvScanRaw(db, bytes("a1"), bytes("a3"), 0, 64, 5);
      REQUIRE(found.hasValues());
      CHECK(text(found.value(0)) == "value");
      CHECK(text(found.value(1)) == "value");
      CHECK(found.valueSize(1) == 11);
      CHECK(found.bytes().size() == 17 + 2 * (4 + 2 + 2 + 4 + 5));
   }
   {
      // The row limit, and going on from the last key
      auto found = kvScanRaw(db, {}, {}, 0, 2, 0);
      CHECK(keys(found) == "a1,a2");
      CHECK(found.more());
      CHECK(found.need() == 0);
      std::string last = text(found.key(1));
      found            = kvScanRaw(db, bytes(last), {}, scanLowerExcluded, 3, 0);
      CHECK(keys(found) == "a3,a4,a5");
      CHECK(found.more());
      last  = text(found.key(2));
      found = kvScanRaw(db, bytes(last), {}, scanLowerExcluded, 3, 0);
      CHECK(keys(found) == "b1");
      CHECK(!found.more());
      // Exactly the rows asked for: maxRows stopped it, so it says there is
      // more without looking further, and the next call returns no row
      found = kvScanRaw(db, bytes("a5"), {}, scanLowerExcluded, 1, 0);
      CHECK(keys(found) == "b1");
      CHECK(found.more());
      found = kvScanRaw(db, bytes("b1"), {}, scanLowerExcluded, 1, 0);
      CHECK(found.size() == 0);
      CHECK(!found.more());
      found = kvScanRaw(db, {}, {}, 0, 6, 0);
      CHECK(found.size() == 6);
      CHECK(found.more());
      // In reverse the last key is the upper bound, not included
      found = kvScanRaw(db, {}, bytes("a3"), scanReverse, 3, 0);
      CHECK(keys(found) == "a2,a1");
      CHECK(!found.more());
   }
   {
      // Room: whole rows only. A result with one row and its value takes
      // 17 + 4 + 2 + 2 + 4 + 11 bytes; one byte less holds none of it, and
      // the answer says what would.
      char           dest[64];
      const auto     scan = [&](std::int32_t room)
      {
         auto size = raw::kvScan(db, nullptr, 0, nullptr, 0, 0, dest, room, 64, all);
         return ScanResultView{std::span<const char>{dest, static_cast<std::size_t>(size)}};
      };
      auto found = scan(40);
      CHECK(keys(found) == "a1");
      CHECK(found.more());
      CHECK(found.need() == 63);
      found = scan(39);
      CHECK(found.size() == 0);
      CHECK(found.more());
      CHECK(found.need() == 40);
      CHECK(found.bytes().size() == 17);
      found = scan(63);
      CHECK(keys(found) == "a1,a2");
      CHECK(found.more());
      CHECK(found.need() == 86);
   }
   {
      // The one-row searches of the SDK
      CHECK(text(kvGreaterEqualRow(db, bytes("a3"), 1)->key) == "a3");
      CHECK(text(kvGreaterEqualRow(db, bytes("a3"), 1, 0, true)->key) == "a4");
      CHECK(text(kvGreaterEqualRow(db, bytes("a5"), 0, 0, true)->key) == "b1");
      CHECK(!kvGreaterEqualRow(db, bytes("a5"), 1, 0, true).has_value());
      CHECK(!kvGreaterEqualRow(db, bytes("b1"), 0, 0, true).has_value());
      CHECK(text(kvLessThanRow(db, bytes("a3"), 1)->key) == "a2");
      CHECK(text(kvLessThanRow(db, bytes("b1"), 0)->key) == "a5");
      CHECK(!kvLessThanRow(db, bytes("b1"), 1).has_value());
      CHECK(!kvLessThanRow(db, bytes("a1"), 0).has_value());
      CHECK(text(kvMaxRow(db, bytes("a"))->key) == "a5");
      CHECK(text(kvMaxRow(db, bytes(""))->key) == "b1");
      CHECK(!kvMaxRow(db, bytes("c")).has_value());
      CHECK(text(kvMaxRow(db, bytes("a"))->value) == "value of a5");
   }
   raw::kvClose(db);
   raw::kvClose(before);
   raw::kvClose(after);
}

TEST_CASE("tester: kvRemoveRange removes the rows a scan would return", "[tester-kv]")
{
   TestChain t;
   auto before = open("tj/");
   auto after  = open("tl/");
   kvPutRaw(before, bytes("z"), bytes("before"));
   kvPutRaw(after, bytes(""), bytes("after"));
   auto db = open("tk/");
   for (std::string_view key : {"a1", "a2", "a3", "a4", "a5", "b1"})
      kvPutRaw(db, bytes(key), bytes("v"));

   auto removed = kvRemoveRangeRaw(db, bytes("a2"), bytes("a4"));
   CHECK(removed.removed == 2);
   CHECK(!removed.more);
   CHECK(keys(kvScanRaw(db, {}, {}, 0, 64, 0)) == "a1,a4,a5,b1");

   // The row limit: the first of the range go, and the answer says more are left
   removed = kvRemoveRangeRaw(db, {}, bytes("b"), 0, 2);
   CHECK(removed.removed == 2);
   CHECK(removed.more);
   CHECK(keys(kvScanRaw(db, {}, {}, 0, 64, 0)) == "a5,b1");

   // In reverse the last go first
   removed = kvRemoveRangeRaw(db, {}, {}, scanReverse, 1);
   CHECK(removed.removed == 1);
   CHECK(removed.more);
   CHECK(keys(kvScanRaw(db, {}, {}, 0, 64, 0)) == "a5");

   // Exactly the rows asked for: maxRows stopped it, so it says there is
   // more without looking further, and the next call removes nothing
   removed = kvRemoveRangeRaw(db, {}, {}, 0, 1);
   CHECK(removed.removed == 1);
   CHECK(removed.more);
   removed = kvRemoveRangeRaw(db, {}, {}, 0, 1);
   CHECK(removed.removed == 0);
   CHECK(!removed.more);
   kvPutRaw(db, bytes("a5"), bytes("v"));

   // An empty range, and all that is left: only the handle's own rows
   removed = kvRemoveRangeRaw(db, bytes("b"), {});
   CHECK(removed.removed == 0);
   CHECK(!removed.more);
   removed = kvRemoveRangeRaw(db, {}, {});
   CHECK(removed.removed == 1);
   CHECK(!removed.more);
   CHECK(kvScanRaw(db, {}, {}, 0, 64, 0).empty());
   CHECK(text(*kvGetRaw(before, bytes("z"))) == "before");
   CHECK(text(*kvGetRaw(after, bytes(""))) == "after");
   raw::kvClose(db);
   raw::kvClose(before);
   raw::kvClose(after);
}
