// The table of database handles of one instance, and the two handles an
// instance starts with (doc/consensus/host-api.md, "The two handles a
// service starts with"). The cases are those of the Rust node's tests of
// the same rule (rust/node/psinode-native/src/bucket_set.rs and
// db_mode.rs), with the same numbers.

#include <psibase/BucketSet.hpp>

#include <psibase/ExecutionContext.hpp>
#include <psibase/Failure.hpp>
#include <psibase/nativeTables.hpp>

#include <catch2/catch_all.hpp>

#include <optional>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

using namespace psibase;

namespace
{
   const std::uint32_t    limit   = WasmConfigRow{}.maxHandles;
   const std::string_view tooMany = "Too many database handles";
   const std::string_view noSuch  = "Invalid bucket";

   std::vector<char> bytes(std::string_view text)
   {
      return {text.begin(), text.end()};
   }

   Bucket entry(std::string_view prefix, KvMode mode)
   {
      return {DbId::service, bytes(prefix), mode};
   }

   // A table as an instance's is made: two entries, the second read only.
   BucketSet started()
   {
      return BucketSet::startingWith(
          {entry("own rows", KvMode::readWrite), entry("family", KvMode::read)});
   }

   using Refusal = std::pair<std::string, Cause>;

   // The words and the cause `f` is refused with; none if it is not.
   template <typename F>
   std::optional<Refusal> refusal(F&& f)
   {
      try
      {
         f();
      }
      catch (const Failure& e)
      {
         return Refusal{e.what(), e.cause};
      }
      return std::nullopt;
   }

   Refusal refused(std::string_view words, Cause cause)
   {
      return {std::string(words), cause};
   }

   KvHandle open(BucketSet& table, std::string_view prefix)
   {
      return table.open(DbId::service, bytes(prefix), KvMode::read, limit);
   }

   std::vector<Bucket> imported(std::size_t count)
   {
      std::vector<Bucket> result;
      for (std::size_t i = 0; i < count; ++i)
         result.push_back(
             {DbId::service, std::vector<char>{'i', static_cast<char>(i)}, KvMode::readWrite});
      return result;
   }

   std::vector<KvHandle> handles(std::uint32_t first, std::uint32_t end)
   {
      std::vector<KvHandle> result;
      for (auto number = first; number < end; ++number)
         result.push_back(static_cast<KvHandle>(number));
      return result;
   }
}  // namespace

TEST_CASE("The handles a table starts with have the first numbers and stay")
{
   auto table = started();
   CHECK(table[KvHandle{0}] == entry("own rows", KvMode::readWrite));
   CHECK(table[KvHandle{1}] == entry("family", KvMode::read));
   // Neither is closed, and the refusal changes nothing
   for (auto handle : {KvHandle{0}, KvHandle{1}})
   {
      INFO("close(" << static_cast<std::uint32_t>(handle) << ")");
      CHECK(refusal([&] { table.close(handle); }) == refused(startingHandlesStay, Cause::refused));
   }
   CHECK(startingHandlesStay == "the handles a service starts with cannot be closed");
   CHECK(table[KvHandle{0}] == entry("own rows", KvMode::readWrite));
   CHECK(table[KvHandle{1}] == entry("family", KvMode::read));
   // so their numbers are never given to another handle
   CHECK(open(table, "a") == KvHandle{2});
   CHECK(open(table, "b") == KvHandle{3});
   // A handle opened later is closed as before, once
   table.close(KvHandle{2});
   CHECK(refusal([&] { table.close(KvHandle{2}); }) == refused(noSuch, Cause::refused));
   CHECK(refusal([&] { table.close(KvHandle{4}); }) == refused(noSuch, Cause::refused));
   // the lowest free number
   CHECK(open(table, "c") == KvHandle{2});
   CHECK(table[KvHandle{2}].prefix == bytes("c"));
}

// A table that started with nothing (a verify run's) is as it was: number 0
// is no handle until one is opened, and that one is closed.
TEST_CASE("A table that starts empty has no handle that stays")
{
   auto table = BucketSet::startingWith({});
   for (auto handle : {KvHandle{0}, KvHandle{1}})
   {
      INFO("handle " << static_cast<std::uint32_t>(handle));
      CHECK(refusal([&] { table.close(handle); }) == refused(noSuch, Cause::refused));
      CHECK(refusal([&] { (void)table[handle]; }) == refused(noSuch, Cause::refused));
   }
   CHECK(open(table, "a") == KvHandle{0});
   table.close(KvHandle{0});
   CHECK(open(table, "b") == KvHandle{0});
   // A table that nothing started is the same
   BucketSet plain;
   CHECK(refusal([&] { plain.close(KvHandle{0}); }) == refused(noSuch, Cause::refused));
   CHECK(open(plain, "a") == KvHandle{0});
   plain.close(KvHandle{0});
}

TEST_CASE("The handles a table starts with count against the limit of open handles")
{
   REQUIRE(limit == 64);
   auto table = started();
   for (std::uint32_t number = 2; number < limit; ++number)
      REQUIRE(open(table, "p") == static_cast<KvHandle>(number));
   CHECK(table.buckets.size() == limit);
   CHECK(refusal([&] { open(table, "p"); }) == refused(tooMany, Cause::limit));
   // One closed, one opened: its number
   table.close(KvHandle{40});
   CHECK(open(table, "q") == KvHandle{40});
   CHECK(refusal([&] { open(table, "p"); }) == refused(tooMany, Cause::limit));
}

TEST_CASE("Imported handles go after the ones a table starts with")
{
   auto table = started();
   CHECK(table.add(imported(2), limit) == handles(2, 4));
   CHECK(table[KvHandle{0}].prefix == bytes("own rows"));
   CHECK(table[KvHandle{1}].prefix == bytes("family"));
   CHECK(table[KvHandle{2}].prefix == std::vector<char>{'i', 0});
   // A free number between is used first, the starting ones never
   table.close(KvHandle{2});
   CHECK(table.add(imported(3), limit) == std::vector{KvHandle{2}, KvHandle{4}, KvHandle{5}});
   // The limit counts the two: 6 are held, so 58 more fit and 59 do not
   {
      auto copy = table;
      CHECK(refusal([&] { copy.add(imported(59), limit); }) == refused(tooMany, Cause::limit));
   }
   CHECK(table.add(imported(58), limit) == handles(6, 64));
   CHECK(refusal([&] { table.add(imported(1), limit); }) == refused(tooMany, Cause::limit));
}

// The two handles of `alice`, whose number is 09 17 8F 00 00 00 00 00 as a
// key, in each run mode.
TEST_CASE("The handles an instance starts with follow from its account and its run mode")
{
   const AccountNumber     alice{"alice"};
   const std::vector<char> own{0x09, 0x17, static_cast<char>(0x8F), 0, 0, 0, 0, 0};
   auto                    two = [&](DbId db)
   {
      return std::vector<Bucket>{{db, own, KvMode::readWrite},
                                 {db, {own.begin(), own.begin() + 7}, KvMode::read}};
   };
   for (auto mode :
        {DbMode::transaction(), DbMode::speculative(), DbMode::callback(), DbMode::rpc()})
      CHECK(startingHandles(alice, mode) == two(DbId::service));
   CHECK(static_cast<std::uint32_t>(DbId::service) == 0);
   const std::pair<std::uint8_t, DbId> threads[] = {
       {1, DbId::events1}, {2, DbId::events2}, {3, DbId::events3}};
   for (auto [thread, db] : threads)
   {
      INFO("index thread " << int{thread});
      CHECK(startingHandles(alice, DbMode::index(thread)) == two(db));
      CHECK(static_cast<std::uint32_t>(db) == 16u + thread);
   }
   // A verify run has neither
   CHECK(startingHandles(alice, DbMode::verify()).empty());
   // The modes are the numbers the rule gives them: a write through the
   // second handle is refused where every handle's mode is asked
   CHECK(static_cast<std::uint32_t>(KvMode::readWrite) == 3);
   CHECK(static_cast<std::uint32_t>(KvMode::read) == 1);
   CHECK(two(DbId::service)[1].to_string() == "db=0 prefix=09178F00000000 mode=1");
   CHECK(!two(DbId::service)[1].isWrite());
}
