// What psibase derives from the data members of a reflected record: the
// flattened key type of a table index, a key read through a view of a packed
// row, the "does it have a member named block" check and the GraphQL names
// of connections and edges. All of it reads psio::reflect<T>.
#include <psibase/psibase.hpp>

#include <catch2/catch_all.hpp>
#include <psio/to_hex.hpp>

#include <algorithm>
#include <cstring>
#include <map>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <tuple>
#include <utility>
#include <vector>

namespace tables_test
{
   struct Inner
   {
      std::uint32_t a = 0;
      std::string   b;
      PSIO_REFLECT(Inner, a, b)
   };
   struct Row
   {
      std::uint32_t          id = 0;
      psibase::AccountNumber owner;
      Inner                  inner;
      std::string            note;
      std::uint32_t          other = 0;
      PSIO_REFLECT(Row, id, owner, inner, note, other)
   };
   struct Blocked
   {
      std::uint32_t block = 0;
      PSIO_REFLECT(Blocked, block)
   };
   struct Empty
   {
      PSIO_REFLECT(Empty)
   };
   // Refers to its members; packs as a Row.
   struct RowRef
   {
      std::uint32_t          id;
      psibase::AccountNumber owner;
      psio::pssz_view<Inner> inner;
      std::string_view       note;
      std::uint32_t          other;
      PSIO_REFLECT(RowRef, id, owner, inner, note, other)
   };
   // Another record: the note is missing.
   struct RowWrong
   {
      std::uint32_t          id;
      psibase::AccountNumber owner;
      psio::pssz_view<Inner> inner;
      std::uint32_t          other;
      PSIO_REFLECT(RowWrong, id, owner, inner, other)
   };
   // The members of a Row with another integer size.
   struct RowWide
   {
      std::uint64_t          id;
      psibase::AccountNumber owner;
      psio::pssz_view<Inner> inner;
      std::string_view       note;
      std::uint32_t          other;
      PSIO_REFLECT(RowWide, id, owner, inner, note, other)
   };
   using RowTable = psibase::Table<Row, &Row::id>;
   template <typename U>
   concept CanPut = requires(RowTable& table, const U& value) { table.put(value); };
}  // namespace tables_test

using namespace tables_test;

// What Table<Row>::put accepts is decided when the call is compiled: the
// row, what packs as one (psio::packs_as), what converts to one.
static_assert(psio::packs_as<RowRef, Row>);
static_assert(!psio::packs_as<RowWrong, Row>);
static_assert(!psio::packs_as<RowWide, Row>);
static_assert(CanPut<Row>);
static_assert(CanPut<RowRef>);
static_assert(CanPut<psio::pssz_view<Row>>);
static_assert(CanPut<psio::shared_pssz<Row>>);
static_assert(CanPut<psio::pssz_buffer<Row>>);
static_assert(!CanPut<RowWrong>);
static_assert(!CanPut<RowWide>);
static_assert(!CanPut<Inner>);

// A reflected record in a key is its members, flattened.
static_assert(std::is_same_v<psibase::flatten_key_t<Inner>, std::tuple<std::uint32_t, std::string>>);
static_assert(std::is_same_v<psibase::flatten_key_t<const Inner&>,
                             std::tuple<std::uint32_t, std::string>>);
static_assert(std::is_same_v<psibase::flatten_key_t<psibase::AccountNumber>,
                             std::tuple<std::uint64_t>>);
static_assert(std::is_same_v<psibase::flatten_key_t<std::tuple<psibase::AccountNumber&, Inner>>,
                             std::tuple<std::uint64_t, std::uint32_t, std::string>>);
static_assert(std::is_same_v<psibase::flatten_key_t<Empty>, std::tuple<>>);
static_assert(std::is_same_v<psibase::flatten_key_t<std::uint16_t>, std::tuple<std::uint16_t>>);

static_assert(psibase::detail::has_block_member<Blocked>());
static_assert(!psibase::detail::has_block_member<Row>());
static_assert(!psibase::detail::has_block_member<Empty>());

TEST_CASE("tables: a key is read through a view of the packed row", "[tables]")
{
   const Row  row{7, psibase::AccountNumber{"alice"}, {3, "x"}, "n", 9};
   const auto bytes = psio::to_pssz(row);
   const psio::pssz_view<Row> view{bytes};

   CHECK(psibase::detail::invoke(&Row::id, view) == 7);
   // `other` has the type of `id`: the member is found by its pointer.
   CHECK(psibase::detail::invoke(&Row::other, view) == 9);
   CHECK(psibase::detail::invoke(&Row::owner, view) == psibase::AccountNumber{"alice"});
   CHECK(psibase::detail::invoke(&Row::note, view) == "n");
   CHECK(psibase::detail::invoke(&Row::inner, view).a == 3);
   // and from the row itself
   CHECK(psibase::detail::invoke(&Row::other, row) == 9);
}

#ifndef COMPILING_WASM
// A key-value store in place of the host, for the native test. A handle is
// a key prefix; handle 0 is the whole store.
namespace
{
   // Keys are ordered as bytes
   struct KeyLess
   {
      bool operator()(const std::vector<char>& lhs, const std::vector<char>& rhs) const
      {
         return psibase::compare_wknd(lhs, rhs) == std::weak_ordering::less;
      }
   };
   std::map<std::vector<char>, std::vector<char>, KeyLess> store;
   std::vector<std::vector<char>>                          handles{{}};
   std::vector<char> storeKey(psibase::KvHandle db, const char* key, std::uint32_t len)
   {
      auto result = handles.at(static_cast<std::uint32_t>(db));
      result.insert(result.end(), key, key + len);
      return result;
   }
   // The first key after every key that starts with `prefix`; empty: none
   std::vector<char> prefixEnd(std::vector<char> prefix)
   {
      while (!prefix.empty() && static_cast<unsigned char>(prefix.back()) == 0xff)
         prefix.pop_back();
      if (!prefix.empty())
         ++prefix.back();
      return prefix;
   }
   void put32(std::vector<char>& out, std::uint32_t value)
   {
      for (int i = 0; i < 4; ++i)
         out.push_back(static_cast<char>(value >> (8 * i)));
   }
   void set32(std::vector<char>& out, std::size_t pos, std::uint32_t value)
   {
      for (int i = 0; i < 4; ++i)
         out[pos + i] = static_cast<char>(value >> (8 * i));
   }
}  // namespace
// The host calls Table.hpp makes, by the rules of doc/consensus/host-api.md.
// The SDK gives a destination of its own each time (destSize > 0).
namespace psibase::raw
{
   KvHandle kvOpenAt(KvHandle db, const char* prefix, uint32_t len, KvMode)
   {
      handles.push_back(storeKey(db, prefix, len));
      return static_cast<KvHandle>(handles.size() - 1);
   }
   void         kvClose(KvHandle) {}
   std::int64_t kvGet(KvHandle      db,
                      const char*   key,
                      std::uint32_t keyLen,
                      char*         dest,
                      std::int32_t  destSize,
                      std::uint32_t offset)
   {
      REQUIRE(destSize > 0);
      auto pos = store.find(storeKey(db, key, keyLen));
      if (pos == store.end())
         return -1;
      const auto& value = pos->second;
      if (offset < value.size())
         std::memcpy(dest, value.data() + offset,
                     std::min<std::size_t>(destSize, value.size() - offset));
      return value.size();
   }
   std::int64_t kvScan(KvHandle      db,
                       const char*   lower,
                       std::uint32_t lowerLen,
                       const char*   upper,
                       std::uint32_t upperLen,
                       std::uint32_t flags,
                       char*         dest,
                       std::int32_t  destSize,
                       std::uint32_t maxRows,
                       std::uint32_t maxValue)
   {
      REQUIRE(destSize >= 17);
      REQUIRE(maxRows != 0);
      REQUIRE((flags & ~7u) == 0);
      const std::uint32_t space  = destSize;
      const auto&         prefix = handles.at(static_cast<std::uint32_t>(db));
      // The rows of the range, under the handle's prefix
      auto low   = storeKey(db, lower, lowerLen);
      auto first = (flags & 2) ? store.upper_bound(low) : store.lower_bound(low);
      auto last  = store.end();
      if (upperLen == 0)
      {
         if (auto end = prefixEnd(prefix); !end.empty())
            last = store.lower_bound(end);
      }
      else
      {
         auto high = storeKey(db, upper, upperLen);
         last      = (flags & 4) ? store.upper_bound(high) : store.lower_bound(high);
      }
      std::vector<decltype(store)::const_iterator> range;
      if (last == store.end() || (first != store.end() && !KeyLess{}(last->first, first->first)))
         for (auto pos = first; pos != last; ++pos)
            range.push_back(pos);
      if (flags & 1)
         std::reverse(range.begin(), range.end());
      // As many as were asked for and fit
      maxRows            = std::min<std::uint32_t>(maxRows, 64);
      bool          more = false;
      std::uint32_t need = 0;
      std::uint32_t size = 17;
      std::size_t   rows = 0;
      for (auto pos : range)
      {
         auto copied = std::min<std::uint32_t>(pos->second.size(), maxValue);
         auto with   = size + 4 + 2 + static_cast<std::uint32_t>(pos->first.size() - prefix.size()) +
                       (maxValue != 0 ? 4 + copied : 0);
         if (with > space)
         {
            more = true;
            need = with;
            break;
         }
         size = with;
         ++rows;
         // Stopped by maxRows: true without looking further
         // (doc/consensus/host-api.md, section 2)
         if (rows == maxRows)
         {
            more = true;
            break;
         }
      }
      range.resize(rows);
      // The packed ScanResult (doc/consensus/host-api-vectors/scan-result.json)
      std::vector<char> packed;
      packed.push_back(more ? 1 : 0);
      put32(packed, need);
      put32(packed, 17);
      put32(packed, 0);
      put32(packed, 0);
      for (auto pos : range)
         put32(packed, pos->second.size());
      set32(packed, 9, packed.size());
      std::uint32_t at = 2 * rows;
      for (auto pos : range)
      {
         packed.push_back(static_cast<char>(at));
         packed.push_back(static_cast<char>(at >> 8));
         at += pos->first.size() - prefix.size();
      }
      for (auto pos : range)
         packed.insert(packed.end(), pos->first.begin() + prefix.size(), pos->first.end());
      set32(packed, 13, packed.size());
      if (maxValue != 0)
      {
         at = 4 * rows;
         for (auto pos : range)
         {
            put32(packed, at);
            at += std::min<std::uint32_t>(pos->second.size(), maxValue);
         }
         for (auto pos : range)
            packed.insert(packed.end(), pos->second.begin(),
                          pos->second.begin() + std::min<std::uint32_t>(pos->second.size(), maxValue));
      }
      REQUIRE(packed.size() == size);
      std::memcpy(dest, packed.data(), packed.size());
      return packed.size();
   }
   // Returns the size the row had, or -1 if there was none; an insert only
   // (flags 1) writes nothing where a row is, an update only (2) nothing
   // where none is
   std::int64_t kvPut(KvHandle      db,
                      const char*   key,
                      std::uint32_t keyLen,
                      const char*   value,
                      std::uint32_t valueLen,
                      std::uint32_t flags)
   {
      REQUIRE(flags <= 2);
      auto               storeAt = storeKey(db, key, keyLen);
      auto               pos     = store.find(storeAt);
      const std::int64_t was     = pos == store.end() ? -1 : std::int64_t(pos->second.size());
      if ((flags == 1 && was >= 0) || (flags == 2 && was < 0))
         return was;
      store[storeAt].assign(value, value + valueLen);
      return was;
   }
   void kvRemove(KvHandle db, const char* key, uint32_t keyLen)
   {
      store.erase(storeKey(db, key, keyLen));
   }
}  // namespace psibase::raw

TEST_CASE("tables: a row is stored packed and read back, by value and by view", "[tables]")
{
   using Secondary = psibase::CompositeKey<&Row::owner, &Row::note>;
   using RowTable  = psibase::Table<Row, &Row::id, Secondary{}>;
   const psibase::AccountNumber service{0x0102030405060708ull};
   store.clear();
   RowTable table{psibase::KvHandle{0}, psibase::tablePrefix(service, 2),
                  psibase::KvMode::readWrite};

   const Row  row{7, psibase::AccountNumber{"alice"}, {3, "x"}, "n", 9};
   const auto packed = psio::to_pssz(row);
   table.put(row);

   // What is stored: the PSSZ of the row under the primary key, and the
   // primary key under the secondary key.
   auto primary = psibase::tablePrefix(service, 2);
   primary.push_back(0);
   psio::to_key(std::uint32_t{7}, primary);
   auto secondary = psibase::tablePrefix(service, 2);
   secondary.push_back(1);
   psio::to_key(std::tuple{psibase::AccountNumber{"alice"}, std::string{"n"}}, secondary);
   REQUIRE(store.size() == 2);
   CHECK(store.at(primary) == packed);
   // (the handle supplies the table prefix)
   CHECK(store.at(secondary) == std::vector<char>{0, 0, 0, 0, 7});

   // By value and by view, through either index
   auto value = table.get(std::uint32_t{7});
   REQUIRE(value.has_value());
   CHECK(value->note == "n");
   CHECK(value->inner.b == "x");
   auto view = table.getView(std::uint32_t{7});
   REQUIRE(view.has_value());
   CHECK(std::ranges::equal(view->bytes(), packed));
   CHECK((*view)->owner() == psibase::AccountNumber{"alice"});
   CHECK((*view)->inner().b() == "x");
   CHECK((*view)->other() == 9);
   CHECK(!table.getView(std::uint32_t{8}).has_value());
   auto bySecondary =
       table.getIndex<1>().getView(std::tuple{psibase::AccountNumber{"alice"}, std::string{"n"}});
   REQUIRE(bySecondary.has_value());
   CHECK(*bySecondary == *view);

   // A packed row is stored as it is; its keys are read through its view.
   Row other{8, psibase::AccountNumber{"bob"}, {4, "y"}, "m", 1};
   table.put(psio::shared_pssz<Row>{other});
   CHECK(store.size() == 4);
   CHECK(table.get(std::uint32_t{8})->owner == psibase::AccountNumber{"bob"});
   CHECK(table.getIndex<1>().get(std::tuple{psibase::AccountNumber{"bob"}, std::string{"m"}})->id ==
         8);

   // Replacing a row through a view moves its secondary key.
   other.note        = "moved";
   const auto bytes2 = psio::to_pssz(other);
   table.put(psio::pssz_view<Row>{bytes2});
   CHECK(store.size() == 4);
   CHECK(!table.getIndex<1>().get(std::tuple{psibase::AccountNumber{"bob"}, std::string{"m"}}));
   CHECK(table.getIndex<1>()
             .get(std::tuple{psibase::AccountNumber{"bob"}, std::string{"moved"}})
             ->id == 8);

   // A record that refers to its members packs as the row.
   const auto innerBytes = psio::to_pssz(Inner{5, "z"});
   table.put(RowRef{9, psibase::AccountNumber{"carol"}, psio::pssz_view<Inner>{innerBytes}, "ref", 2});
   CHECK(table.get(std::uint32_t{9})->inner.b == "z");
   CHECK(table.get(std::uint32_t{9})->note == "ref");

   // Removing through a view of the stored row erases every key.
   table.remove(**view);
   CHECK(!table.get(std::uint32_t{7}));
   CHECK(store.size() == 4);
   table.erase(std::uint32_t{8});
   table.erase(std::uint32_t{9});
   CHECK(store.empty());
}

TEST_CASE("tables: a value is read by a key that is still in the answer buffer", "[tables]")
{
   // A key a search found is a view of the SDK's one answer buffer, and a
   // value longer than that buffer takes two reads: the second must still
   // have the key, which the first would have written over.
   store.clear();
   const psibase::KvHandle db{0};
   const std::vector<char> key{'k', 'e', 'y'};
   std::vector<char>       value(3 * psibase::internal::answerRoom().size());
   for (std::size_t i = 0; i < value.size(); ++i)
      value[i] = static_cast<char>(7 * i + (i >> 8));
   psibase::raw::kvPut(db, key.data(), key.size(), value.data(), value.size(), 0);

   auto found = psibase::kvGreaterEqualRow(db, std::span<const char>{}, 0, 0);
   REQUIRE(found.has_value());
   REQUIRE(std::ranges::equal(found->key, key));
   REQUIRE(psibase::internal::inAnswerRoom(found->key.data()));
   CHECK(found->valueSize == value.size());
   auto read = psibase::kvGetRaw(db, found->key);
   REQUIRE(read.has_value());
   CHECK(*read == value);

   // A key of the caller's own is read the short way, as before
   CHECK(!psibase::internal::inAnswerRoom(key.data()));
   CHECK(psibase::kvGetRaw(db, key) == value);
   CHECK(!psibase::kvGetRaw(db, std::span<const char>{"kez", 3}).has_value());
   store.clear();
}

// The row limit's `more` (doc/consensus/host-api.md, section 2): true
// whenever maxRows stopped the scan, without looking further. A range of
// exactly maxRows rows says there is more, and the next call returns no row.
TEST_CASE("tables: a scan of exactly the rows asked for says there is more", "[tables]")
{
   store.clear();
   const psibase::KvHandle db{0};
   for (char key : {'a', 'b', 'c'})
      psibase::raw::kvPut(db, &key, 1, &key, 1, 0);
   char room[256];
   auto scan = [&](std::string_view lower, std::uint32_t flags, std::uint32_t maxRows)
   {
      auto size = psibase::raw::kvScan(db, lower.data(), lower.size(), nullptr, 0, flags, room,
                                       sizeof(room), maxRows, 16);
      return psibase::ScanResultView{std::span<const char>{room, static_cast<std::size_t>(size)}};
   };
   // Fewer rows than asked for: the range is done
   auto all = scan("", 0, 4);
   CHECK(all.size() == 3);
   CHECK(!all.more());
   // Exactly the rows asked for: stopped by maxRows
   auto three = scan("", 0, 3);
   CHECK(three.size() == 3);
   CHECK(three.more());
   CHECK(three.need() == 0);
   // ... and the next call, from after the last key, returns no row
   auto after = scan("c", 2, 3);
   CHECK(after.empty());
   CHECK(!after.more());
   // One row asked for of three, and of the last one
   auto one = scan("", 0, 1);
   CHECK(one.size() == 1);
   CHECK(one.more());
   auto last = scan("c", 0, 1);
   CHECK(last.size() == 1);
   CHECK(last.more());
   store.clear();
}
#endif

// The keys Table.hpp writes: tablePrefix(service, table), the index number,
// then the psio::key encoding of the index's key.
TEST_CASE("tables: the bytes of a primary and of a composite secondary key", "[tables]")
{
   using Secondary = psibase::CompositeKey<&Row::owner, &Row::note>;
   const psibase::AccountNumber service{0x0102030405060708ull};
   const psibase::AccountNumber owner{0x1112131415161718ull};
   const Row                    row{7, owner, {3, "x"}, std::string("n\0m", 3), 9};

   auto hex = [](const std::vector<char>& v) { return psio::to_hex(std::span<const char>{v}); };
   auto key = [&](std::uint8_t index, const auto& k)
   {
      auto result = psibase::tablePrefix(service, 2);
      result.push_back(static_cast<char>(index));
      psibase::detail::appendKey(k, result);
      return result;
   };

   // service, big-endian; table number, big-endian
   CHECK(hex(psibase::tablePrefix(service, 2)) == "01020304050607080002");

   const auto primary = key(0, psibase::detail::invoke(&Row::id, row));
   CHECK(hex(primary) ==
         "01020304050607080002"
         "00"
         "00000007");

   // owner, big-endian; note, with 00 escaped as 00 01 and terminated by 00 00
   const auto secondary = key(1, psibase::detail::invoke(Secondary{}, row));
   CHECK(hex(secondary) ==
         "01020304050607080002"
         "01"
         "1112131415161718"
         "6E00016D0000");

   // A key read through a view of the packed row is the same key.
   const auto                   bytes = psio::to_pssz(row);
   const psio::pssz_view<Row> view{bytes};
   CHECK(key(0, psibase::detail::invoke(&Row::id, view)) == primary);
   CHECK(key(1, psibase::detail::invoke(Secondary{}, view)) == secondary);

   // The key of the first component is a prefix of the full key, ...
   using SecondaryKey = std::tuple<psibase::AccountNumber, std::string>;
   const auto prefix  = key(1, psibase::KeyView{psio::key_prefix<SecondaryKey>(owner)});
   CHECK(hex(prefix) ==
         "01020304050607080002"
         "01"
         "1112131415161718");
   REQUIRE(prefix.size() < secondary.size());
   CHECK(std::equal(prefix.begin(), prefix.end(), secondary.begin()));
   // ... which is what lower_bound(owner) and subindex(owner) search with,
   CHECK(key(1, owner) == prefix);
   // and every key with that prefix is below its upper bound.
   const auto bound = psio::key_prefix_upper_bound(prefix);
   REQUIRE(bound.has_value());
   CHECK(hex(*bound) ==
         "01020304050607080002"
         "01"
         "1112131415161719");
   CHECK(psibase::compare_wknd(secondary, *bound) == std::weak_ordering::less);
}

TEST_CASE("tables: GraphQL connection and edge names", "[tables]")
{
   namespace gql = psio::graphql;
   CHECK(gql::type_name<gql::connection<psio::shared_pssz<Row>>>::value == "RowConnection");
   CHECK(gql::type_name<gql::edge<psio::shared_pssz<Row>>>::value == "RowEdge");
   CHECK(gql::type_name<psibase::WithBlockContext<Row>>::value == "RowWithBlockContext");
   // An event query's connection is named after the event, not after its node
   CHECK(gql::type_name<gql::connection<psibase::WithBlockContext<Row>>>::value ==
         "RowConnection");
   CHECK(gql::type_name<gql::edge<psibase::WithBlockContext<Row>>>::value == "RowEdge");
}

// The two handles a service starts with (gofractally/psibase#3406): which
// opens the service library answers from them, and that it leaves every
// other to the db service. These are the cases of the Rust library's test
// of the same rule (rust/psibase_service/src/lib.rs,
// which_opens_the_two_starting_handles_answer), under its rule numbers.
TEST_CASE("tables: which opens the two starting handles answer", "[tables]")
{
   using psibase::DbId;
   using psibase::KvMode;
   using Answer = std::optional<psibase::StartingHandle>;

   // An account; a table of its own (its 8 bytes as a key, then 00 01)
   const psibase::AccountNumber own{0x09178f0000000040ull};
   const auto                   table = psibase::tablePrefix(own, 1);
   REQUIRE(psio::to_hex(std::span<const char>{table}) == "09178F00000000400001");
   const std::vector<char> ownKey(table.begin(), table.begin() + 8);
   const std::vector<char> family(table.begin(), table.begin() + 7);
   const std::vector<char> six(table.begin(), table.begin() + 6);
   // (the account beside it: the same but for the last byte)
   auto beside = table;
   beside[7]   = 0x41;
   // (another account's)
   auto other = table;
   other[0] ^= 1;

   auto answer = [&](DbId db, int mode, std::span<const char> prefix) -> Answer
   {
      return psibase::startingHandle(own, db, static_cast<KvMode>(static_cast<std::uint8_t>(mode)),
                                     prefix);
   };
   // The two are the numbers 0 and 1; each holds 8 or 7 bytes of a prefix.
   CHECK(static_cast<std::uint32_t>(psibase::startingOwnHandle) == 0);
   CHECK(static_cast<std::uint32_t>(psibase::startingFamilyHandle) == 1);
   const Answer handle0 = psibase::StartingHandle{psibase::startingOwnHandle, 8};
   const Answer handle1 = psibase::StartingHandle{psibase::startingFamilyHandle, 7};
   const Answer neither;

   // RULE 16: under the service's own 8 bytes, in every mode: handle 0,
   // which holds those 8.
   for (int mode : {1, 2, 3})
   {
      INFO("mode " << mode);
      CHECK(answer(DbId::service, mode, table) == handle0);
      CHECK(answer(DbId::service, mode, ownKey) == handle0);
   }

   // RULE 17: to read, under the 7 bytes and not under the 8: handle 1,
   // which holds those 7.
   CHECK(answer(DbId::service, 1, beside) == handle1);
   CHECK(answer(DbId::service, 1, family) == handle1);

   // RULE 18: every other open is the db service's to grant or to refuse.
   // A write under the 7 bytes:
   for (int mode : {2, 3})
   {
      INFO("mode " << mode);
      CHECK(answer(DbId::service, mode, beside) == neither);
      CHECK(answer(DbId::service, mode, family) == neither);
   }
   // A number that is no mode to open in:
   for (int mode : {0, 4})
   {
      INFO("mode " << mode);
      CHECK(answer(DbId::service, mode, table) == neither);
      CHECK(answer(DbId::service, mode, beside) == neither);
   }
   // A prefix under neither: too short, or another account's.
   for (int mode : {1, 2, 3})
   {
      INFO("mode " << mode);
      CHECK(answer(DbId::service, mode, six) == neither);
      CHECK(answer(DbId::service, mode, std::span<const char>{}) == neither);
      CHECK(answer(DbId::service, mode, other) == neither);
   }
   // Another database, though the prefix is the service's own:
   for (DbId db : {DbId::writeOnly, DbId::native, DbId::blockLog, DbId::events1, DbId::subjective,
                   DbId::session, DbId::temporary})
   {
      for (int mode : {1, 2, 3})
      {
         INFO("database " << static_cast<std::uint32_t>(db) << ", mode " << mode);
         CHECK(answer(db, mode, table) == neither);
         CHECK(answer(db, mode, beside) == neither);
      }
   }

   // Three inputs the cases above do not have (the Rust library's tests
   // a_prefix_that_leaves_the_account_at_its_seventh_byte_is_under_neither,
   // a_number_above_four_is_no_mode_to_open_in and
   // each_byte_of_the_account_is_compared_at_its_place).

   // A prefix that leaves the account only at its 7th byte is under
   // neither handle. (A rule that asked for 7 bytes and compared 6 of
   // them for handle 1 passes every case above: `beside` differs at the
   // 8th byte, `other` at the 1st, and `six` is not 7 bytes long.)
   {
      auto seventh = table;
      seventh[6] ^= 1;
      const std::vector<char> seventh8(seventh.begin(), seventh.begin() + 8);
      const std::vector<char> seventh7(seventh.begin(), seventh.begin() + 7);
      for (int mode : {1, 2, 3})
      {
         INFO("mode " << mode);
         CHECK(answer(DbId::service, mode, seventh) == neither);
         CHECK(answer(DbId::service, mode, seventh8) == neither);
         CHECK(answer(DbId::service, mode, seventh7) == neither);
      }
   }

   // A number above 4 is no mode to open in. (A rule that looked at the
   // two low bits of the number would take 5 for 1, and 7 and 255 for 3.)
   for (int mode : {5, 7, 255})
   {
      INFO("mode " << mode);
      CHECK(answer(DbId::service, mode, table) == neither);
      CHECK(answer(DbId::service, mode, beside) == neither);
   }

   // Each byte of the account is compared at its own place: an account of
   // eight different bytes (`own` has four bytes of zero, and a rule that
   // took those in another order would not be seen with it), a prefix
   // with one of them changed, and a prefix with two of them in each
   // other's place.
   {
      const psibase::AccountNumber different{0x0123456789abcdefull};
      const auto                   differentTable = psibase::tablePrefix(different, 1);
      REQUIRE(psio::to_hex(std::span<const char>{differentTable}) == "0123456789ABCDEF0001");
      auto answerOf = [&](int mode, std::span<const char> prefix) -> Answer
      {
         return psibase::startingHandle(different, DbId::service,
                                        static_cast<KvMode>(static_cast<std::uint8_t>(mode)),
                                        prefix);
      };
      for (int mode : {1, 2, 3})
      {
         INFO("mode " << mode);
         CHECK(answerOf(mode, differentTable) == handle0);
      }
      const std::vector<char> differentFamily(differentTable.begin(), differentTable.begin() + 7);
      CHECK(answerOf(1, differentFamily) == handle1);
      for (std::size_t byte = 0; byte < 8; ++byte)
      {
         INFO("byte " << byte);
         auto changed = differentTable;
         changed[byte] ^= 1;
         // (the 8th byte changed is the account beside it: read by handle
         // 1; any of the first 7 is under neither)
         CHECK(answerOf(1, changed) == (byte == 7 ? handle1 : neither));
         CHECK(answerOf(2, changed) == neither);
         CHECK(answerOf(3, changed) == neither);
      }
      for (std::size_t first = 0; first < 7; ++first)
      {
         INFO("bytes " << first << " and " << first + 1);
         auto swapped = differentTable;
         std::swap(swapped[first], swapped[first + 1]);
         for (int mode : {1, 2, 3})
            CHECK(answerOf(mode, swapped) == neither);
      }
   }
}
