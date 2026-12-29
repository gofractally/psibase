#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <unistd.h>
#include <atomic>
#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers.hpp>
#include <catch2/reporters/catch_reporter_event_listener.hpp>
#include <catch2/reporters/catch_reporter_registrars.hpp>
#include <csignal>
#include <cerrno>
#include <charconv>
#include <string>
#include <vector>
#include <filesystem>
#include <fstream>
#include <map>
#include <random>
#include <set>
#include <algorithm>
#include <optional>
#include <psibase/CpuAccounting.hpp>
#include <psibase/ForkDb.hpp>
#include <psibase/SnapshotHeader.hpp>
#include <psibase/Socket.hpp>
#include <psibase/api.hpp>
#include <psibase/db.hpp>
#include <psibase/indexRequests.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/stateDelta.hpp>
#include <psibase/stateDeltaMerger.hpp>
#include <psibase/stateDeltaPrune.hpp>
#include <psibase/storageLayout.hpp>
#include <psio/key.hpp>
#include <rapidjson/document.h>
#include <iterator>
#include <tuple>
// The engine's test seam for a system that refuses address space
#include <sal/block_allocator.hpp>
#include <thread>
using namespace psibase;
namespace
{
   const psibase::storage::database_config config{1 << 27, 1 << 27, 1 << 27, 1 << 27};
   // Every case makes a database of its own, and each is some hundred
   // megabytes. All of them go into ONE folder of this run of the program,
   // made new in the temporary folder ($TMPDIR) when the run starts and
   // removed when it ends. A run that is killed removes nothing: its folder
   // goes with the temporary folder it was given (tests/run-suite.sh gives
   // the whole test run one and removes it).
   std::filesystem::path& testRoot()
   {
      static std::filesystem::path root;
      return root;
   }
   std::filesystem::path directory(std::string_view name)
   {
      static std::atomic<unsigned> count = 0;
      if (testRoot().empty())
         throw std::runtime_error("the folder of the test run was not made");
      return testRoot() / (std::string(name) + "-" + std::to_string(count++));
   }
   std::span<const char> span(std::string_view s)
   {
      return {s.data(), s.size()};
   }

   struct TestDatabaseCleanup : Catch::EventListenerBase
   {
      using Catch::EventListenerBase::EventListenerBase;
      void testRunStarting(const Catch::TestRunInfo&) override
      {
         auto pattern =
             (std::filesystem::temp_directory_path() / "psibase-storage-tests-XXXXXX").string();
         if (!::mkdtemp(pattern.data()))
            throw std::system_error(errno, std::generic_category(), "mkdtemp " + pattern);
         testRoot() = pattern;
      }
      void testRunEnded(const Catch::TestRunStats&) override
      {
         std::error_code ec;
         if (!testRoot().empty())
            std::filesystem::remove_all(testRoot(), ec);
      }
   };
   CATCH_REGISTER_LISTENER(TestDatabaseCleanup)
   std::string value(Database& db, DbId id, std::string_view key = "contract")
   {
      auto v = db.kvGetRaw(id, span(key));
      return v ? std::string(v->begin(), v->end()) : "<missing>";
   }
   void put(Database& db, DbId id, std::string_view v, std::string_view key = "contract")
   {
      db.kvPutRaw(id, span(key), span(v));
   }
   Checksum256 blockId(std::uint32_t number, unsigned fork = 0)
   {
      Checksum256 id{};
      for (unsigned i = 0; i < 4; ++i)
         id[i] = number >> (24 - 8 * i);
      id.back() = fork;
      return id;
   }
   ConstRevisionPtr revision(SharedDatabase&    shared,
                             WriterPtr          writer,
                             const Checksum256& id,
                             const Checksum256& previous,
                             std::string_view   v)
   {
      Database db(shared, shared.emptyRevision());
      auto     session = db.startWrite(writer);
      put(db, DbId::service, v);
      StatusRow status{};
      status.head                  = BlockInfo{};
      status.head->header.previous = previous;
      db.kvPut(StatusRow::db, statusKey(), status);
      return session.writeRevision(id);
   }
   struct TestSocket : AutoCloseSocket
   {
      unsigned   closedCallbacks = 0;
      void       send(Writer&, std::span<const char>, std::uint32_t) override {}
      SocketInfo info() const override { return HttpSocketInfo{}; }
      void       onClose(const std::optional<std::string>&) noexcept override { ++closedCallbacks; }
   };
}  // namespace

TEST_CASE("psitri native database preserves complete nested root frames", "[storage][psitri]")
{
   auto path = directory("nested");
   {
      SharedDatabase shared(path, config, psibase::storage::open_mode::create_new);
      auto           writer = shared.createWriter();
      Database       db(shared, shared.emptyRevision());
      auto           outer = db.startWrite(writer);
      for (unsigned i = 0; i < numChainDatabases; ++i)
         put(db, DbId(i), "outer");
      {
         auto inner = db.startWrite(writer);
         for (unsigned i = 0; i < numChainDatabases; ++i)
            put(db, DbId(i), "inner");
         inner.commit();
      }
      {
         auto aborted = db.startWrite(writer);
         for (unsigned i = 0; i < numChainDatabases; ++i)
            put(db, DbId(i), "must-abort");
      }
      for (unsigned i = 0; i < numChainDatabases; ++i)
         REQUIRE(value(db, DbId(i)) == "inner");
      auto retained = outer.writeRevision(blockId(1));
      shared.setHead(*writer, retained);
      {
         Database branch(shared, retained);
         auto     aborted = branch.startWrite(writer);
         {
            auto inner = branch.startWrite(writer);
            put(branch, DbId::service, "nested-commit");
            inner.commit();
         }
      }
      Database read(shared, retained);
      auto     session = read.startRead();
      for (unsigned i = 0; i < numChainDatabases; ++i)
         REQUIRE(value(read, DbId(i)) == "inner");
   }
   {
      SharedDatabase reopened(path, config, psibase::storage::open_mode::read_only);
      Database       db(reopened, reopened.getHead());
      auto           session = db.startRead();
      for (unsigned i = 0; i < numChainDatabases; ++i)
         REQUIRE(value(db, DbId(i)) == "inner");
   }
}

TEST_CASE("an exact read answers what it always did", "[storage][psitri][point]")
{
   // What an exact read answers, case by case (gofractally/psibase#2402): the
   // read went from a positioned cursor to the store's point read, and nothing
   // a caller sees may differ. The Rust node's storage_contract.rs has the
   // same cases (an_exact_read_answers_what_it_always_did).
   namespace st = psibase::storage;
   using Roots  = std::vector<st::shared_root>;
   st::database db(directory("point"), config, st::open_mode::create_new);
   auto         w = db.start_write_session();
   auto         r = db.start_read_session();
   std::string  large(300'000, '\0');
   for (std::size_t i = 0; i < large.size(); ++i)
      large[i] = char(i * 31 % 251);
   auto put = [&](st::shared_root& root, std::string_view key, std::string_view v)
   { w->upsert(root, span(key), span(v)); };
   auto putRoots = [&](st::shared_root& root, std::string_view key, const Roots& roots)
   { w->upsert(root, span(key), std::span<const st::shared_root>(roots)); };
   using namespace std::string_view_literals;

   st::shared_root leaf;
   put(leaf, "leaf", "in the list");
   st::shared_root root;
   put(root, "empty", "");
   put(root, "small", "value");
   put(root, "large", large);
   put(root, "key", "k");
   put(root, "\0"sv, "zero");
   putRoots(root, "list", {leaf, nullptr, leaf});
   putRoots(root, "none", {});

   // What each kind of caller is given: the answer, the value buffer and the
   // roots, each of which starts with something in it. Null roots read "0".
   struct Answer
   {
      bool        found;
      std::string value;
      std::string roots;
      bool        operator==(const Answer&) const = default;
   };
   auto read = [&](st::read_session& s, const st::shared_root& from, std::string_view key,
                   bool value, bool roots)
   {
      std::vector<char> v{'s', 't', 'a', 'l', 'e'};
      Roots             l{leaf};
      bool        found = s.get(from, span(key), value ? &v : nullptr, roots ? &l : nullptr);
      std::string which;
      for (const auto& x : l)
         which += x ? '1' : '0';
      return Answer{found, std::string(v.begin(), v.end()), which};
   };
   auto whole = [&](st::read_session& s, const st::shared_root& from, std::string_view key)
   {
      auto v = s.get(from, span(key));
      return v ? std::string(v->begin(), v->end()) : std::string("<missing>");
   };
   const Answer untouched{false, "stale", "1"};
   for (st::read_session* s : {r.get(), static_cast<st::read_session*>(w.get())})
   {
      // bytes: the value replaces what the buffer held; roots are emptied
      for (auto [key, expect] : {std::pair{"empty"sv, ""sv},
                                 {"small"sv, "value"sv},
                                 {"large"sv, std::string_view{large}},
                                 {"key"sv, "k"sv},
                                 {"\0"sv, "zero"sv}})
      {
         CHECK(read(*s, root, key, true, true) == Answer{true, std::string(expect), ""});
         CHECK(read(*s, root, key, true, false) == Answer{true, std::string(expect), "1"});
         CHECK(read(*s, root, key, false, true) == Answer{true, "stale", ""});
         CHECK(read(*s, root, key, false, false) == Answer{true, "stale", "1"});
         CHECK(whole(*s, root, key) == expect);
      }
      // no such key, also beside keys it is a prefix of or that it extends:
      // nothing the caller passed is touched
      for (auto key : {"missing"sv, ""sv, "ke"sv, "keys"sv, "key\0"sv, "smal"sv, "small\0"sv,
                       "lis"sv, "list\0"sv, "list\0\0\0\0"sv, "listcount"sv, "\0\0"sv, "\xff"sv})
      {
         INFO(std::string(key));
         for (auto [value, roots] :
              {std::pair{true, true}, {true, false}, {false, true}, {false, false}})
            CHECK(read(*s, root, key, value, roots) == untouched);
         CHECK(whole(*s, root, key) == "<missing>");
      }
      // a null root has no keys
      CHECK(read(*s, nullptr, "small", true, true) == untouched);
      // a root list: there for every caller; a byte buffer is emptied, the
      // roots are given to who asks for them, empty entries included
      CHECK(read(*s, root, "list", true, true) == Answer{true, "", "101"});
      CHECK(read(*s, root, "list", false, true) == Answer{true, "stale", "101"});
      CHECK(read(*s, root, "list", true, false) == Answer{true, "", "1"});
      CHECK(read(*s, root, "list", false, false) == Answer{true, "stale", "1"});
      CHECK(whole(*s, root, "list") == "");
      CHECK(read(*s, root, "none", true, true) == Answer{true, "", ""});
      CHECK(read(*s, root, "none", true, false) == Answer{true, "", "1"});
      Roots roots;
      REQUIRE(s->get(root, span("list"), nullptr, &roots));
      REQUIRE(roots.size() == 3);
      CHECK(whole(*s, roots[0], "leaf") == "in the list");
      CHECK(whole(*s, roots[2], "leaf") == "in the list");
      // through changes kept aside: a key they do not name is read from the
      // tree, a root list as a key with no bytes
      st::delta changes;
      changes.put(span("small"), span("pending"));
      changes.put(span("new"), span(""));
      changes.erase(span("large"));
      auto through = [&](std::string_view key)
      {
         std::vector<char> v{'s', 't', 'a', 'l', 'e'};
         bool              found = s->get(root, changes, span(key), &v);
         CHECK(found == s->get(root, changes, span(key), nullptr));
         return std::pair{found, std::string(v.begin(), v.end())};
      };
      CHECK(through("small") == std::pair{true, std::string("pending")});
      CHECK(through("new") == std::pair{true, std::string()});
      CHECK(through("large") == std::pair{false, std::string("stale")});
      CHECK(through("key") == std::pair{true, std::string("k")});
      CHECK(through("empty") == std::pair{true, std::string()});
      CHECK(through("ke") == std::pair{false, std::string("stale")});
      CHECK(through("list") == std::pair{true, std::string()});
   }

   // Inside a write session, before anything is published: each change is
   // read back at once, and a root taken before it still reads as it did.
   const auto before = root;
   put(root, "added", "1");
   CHECK(read(*w, root, "added", true, true) == Answer{true, "1", ""});
   CHECK(read(*w, before, "added", true, true) == untouched);
   put(root, "small", large);
   CHECK(whole(*w, root, "small") == large);
   CHECK(whole(*w, before, "small") == "value");
   put(root, "large", "");
   CHECK(read(*w, root, "large", true, false) == Answer{true, "", "1"});
   CHECK(whole(*w, before, "large") == large);
   w->remove(root, span("key"));
   CHECK(read(*w, root, "key", true, true) == untouched);
   CHECK(whole(*w, before, "key") == "k");
   w->remove(root, span("list"));
   CHECK(read(*w, root, "list", true, true) == untouched);
   CHECK(read(*w, before, "list", true, true) == Answer{true, "", "101"});
   // a root list where bytes were, and bytes where a root list was
   putRoots(root, "empty", {leaf});
   CHECK(read(*w, root, "empty", true, true) == Answer{true, "", "1"});
   put(root, "none", "bytes now");
   CHECK(read(*w, root, "none", true, true) == Answer{true, "bytes now", ""});
   CHECK(!w->get(w->get_top_root(), span("added"), nullptr, nullptr));  // nothing was published
   // the reader that was open all along reads the same unpublished roots
   CHECK(read(*r, root, "added", true, true) == Answer{true, "1", ""});
   CHECK(read(*r, root, "key", true, true) == untouched);
   CHECK(read(*r, root, "empty", true, true) == Answer{true, "", "1"});
}

TEST_CASE("an exact read agrees with the cursor read on a tree of many pages",
          "[storage][psitri][point]")
{
   // The exact read against the read it replaced (gofractally/psibase#2402),
   // on a tree large enough to have many pages and to have had them split,
   // edited in place, emptied and given new prefixes. The old read is written
   // here from the range read, which still is what the exact read was: a
   // lower bound, a key compare and the value or the roots through the
   // cursor. A model (std::map) is the third opinion. The Rust node's
   // storage_contract.rs has the same test.
   namespace st = psibase::storage;
   using Roots  = std::vector<st::shared_root>;
   st::database    db(directory("point-many"), config, st::open_mode::create_new);
   auto            w = db.start_write_session();
   auto            r = db.start_read_session();
   std::mt19937_64 rng(2402);
   auto            below = [&](std::uint64_t n) { return rng() % n; };
   auto            random = [&](std::size_t n)
   {
      std::string s(n, '\0');
      for (auto& c : s)
         c = char(rng());
      return s;
   };
   auto text = [&](std::size_t n, unsigned alphabet)
   {
      std::string s(n, 'a');
      for (auto& c : s)
         c = char('a' + below(alphabet));
      return s;
   };

   // The trees the root lists hold: each says which it is.
   Roots leaves(8);
   for (std::size_t i = 0; i < leaves.size(); ++i)
      w->upsert(leaves[i], span("id"), span(std::to_string(i)));
   auto signature = [&](const Roots& list)
   {
      std::string s;
      for (const auto& x : list)
      {
         if (!x)
            s += "-,";
         else
         {
            auto v = r->get(x, span("id"));
            s += (v ? std::string(v->begin(), v->end()) : std::string("?")) + ",";
         }
      }
      return s;
   };
   auto randomList = [&]
   {
      Roots list(below(5));
      for (auto& x : list)
         if (below(4))
            x = leaves[below(leaves.size())];
      return list;
   };

   struct Entry
   {
      bool        list = false;
      std::string value;
      std::string roots;
   };
   std::map<std::string, Entry> model;
   st::shared_root              root;
   std::size_t                  largeLeft = 6;
   auto                         randomValue = [&]() -> std::string
   {
      auto kind = below(100);
      if (kind < 15)
         return {};
      if (kind < 85)
         return random(1 + below(60));
      if (kind == 99 && largeLeft)
      {
         --largeLeft;
         return random(300'000);  // in several allocations
      }
      return random(2000 + below(4000));  // outside the page, one allocation
   };
   auto putBytes = [&](const std::string& key, std::string value)
   {
      w->upsert(root, span(key), span(value));
      model[key] = {false, std::move(value), {}};
   };
   auto putList = [&](const std::string& key, const Roots& list)
   {
      w->upsert(root, span(key), std::span<const st::shared_root>(list));
      model[key] = {true, {}, signature(list)};
   };
   auto remove = [&](const std::string& key)
   {
      w->remove(root, span(key));
      model.erase(key);
   };

   // Keys: the empty key; short ones over four letters, so most are a
   // strict prefix or an extension of others; a long prefix in common; 1024
   // bytes; a long tail after a short head; and binary ones.
   std::set<std::string> made{std::string()};
   const auto            common = text(200, 26);
   const auto            kilo   = random(1000);
   while (made.size() < 5'000)
      made.insert(text(1 + below(8), 4));
   while (made.size() < 10'000)
      made.insert(common + text(1 + below(7), 5));
   while (made.size() < 10'300)
      made.insert(below(2) ? kilo + random(24) : random(1024));
   while (made.size() < 11'300)
      made.insert(text(2, 26) + random(500));
   while (made.size() < 21'000)
      made.insert(random(1 + below(40)));
   std::vector<std::string> keys(made.begin(), made.end());
   std::shuffle(keys.begin(), keys.end(), rng);
   for (const auto& key : keys)
      putBytes(key, randomValue());
   // Root lists: under a 1024-byte key, under a key that is a prefix of
   // others, under one that extends others, and under ordinary ones.
   std::vector<std::string> lists{kilo + random(24), common, common + "abcabcabc", text(3, 4),
                                  random(20),        random(20), random(20),        random(20)};
   for (std::size_t i = 0; i < lists.size(); ++i)
      putList(lists[i], i == 0 ? Roots{leaves[1], nullptr, leaves[2]} : randomList());
   const std::string becomesList = keys[0];
   keys.erase(keys.begin());

   struct Answer
   {
      bool        found;
      std::string value;
      std::string roots;
      bool        operator==(const Answer&) const = default;
   };
   const std::string stale = "stale";
   const std::string staleRoots = signature({leaves[0]});
   auto              exact = [&](st::read_session& s, const std::string& key, bool value, bool roots)
   {
      std::vector<char> v(stale.begin(), stale.end());
      Roots             l{leaves[0]};
      bool found = s.get(root, span(key), value ? &v : nullptr, roots ? &l : nullptr);
      return Answer{found, std::string(v.begin(), v.end()), signature(l)};
   };
   // The read as it was: the first key >= key, which must be the key, and
   // what readValue gives for the cursor's position.
   auto cursor = [&](st::read_session& s, const std::string& key, bool value, bool roots)
   {
      std::vector<char> v(stale.begin(), stale.end());
      Roots             l{leaves[0]};
      std::vector<char> at;
      bool              found = s.get_greater_equal(root, span(key), 0, &at, nullptr, nullptr) &&
                                std::string_view(at.data(), at.size()) == key;
      if (found)
         s.get_greater_equal(root, span(key), 0, &at, value ? &v : nullptr, roots ? &l : nullptr);
      return Answer{found, std::string(v.begin(), v.end()), signature(l)};
   };
   auto expected = [&](const std::string& key, bool value, bool roots)
   {
      auto it = model.find(key);
      if (it == model.end())
         return Answer{false, stale, staleRoots};
      return Answer{true, value ? it->second.value : stale,
                    roots ? it->second.roots : staleRoots};
   };
   auto name = [](const std::string& key)
   {
      std::string s = std::to_string(key.size()) + " bytes: ";
      for (std::size_t i = 0; i < key.size() && i < 48; ++i)
      {
         char hex[3];
         std::snprintf(hex, sizeof(hex), "%02x", static_cast<unsigned char>(key[i]));
         s += hex;
      }
      return s;
   };
   std::size_t compared = 0;
   auto        compare  = [&](const std::string& key)
   {
      for (st::read_session* s : {r.get(), static_cast<st::read_session*>(w.get())})
         for (auto [value, roots] :
              {std::pair{true, false}, {true, true}, {false, false}, {false, true}})
         {
            const auto got = exact(*s, key, value, roots);
            if (got != cursor(*s, key, value, roots) || got != expected(key, value, roots))
               FAIL("the exact read differs at key " << name(key) << " (value " << value
                                                    << ", roots " << roots << ")");
            ++compared;
         }
   };
   // Every key ever used, and each one byte shorter, one byte longer and
   // with its last byte changed.
   std::vector<std::string> used(keys);
   used.insert(used.end(), lists.begin(), lists.end());
   used.push_back(becomesList);
   auto compareAll = [&]
   {
      for (const auto& key : used)
      {
         compare(key);
         compare(key + char(below(256)));
         if (!key.empty())
         {
            compare(key.substr(0, key.size() - 1));
            auto flipped = key;
            flipped.back() ^= char(1 + below(255));
            compare(flipped);
         }
      }
   };
   compareAll();

   // A third removed, a third written again, and the kind of value changed
   // both ways.
   std::shuffle(keys.begin(), keys.end(), rng);
   for (std::size_t i = 0; i < keys.size() / 3; ++i)
      remove(keys[i]);
   for (std::size_t i = keys.size() / 3; i < 2 * keys.size() / 3; ++i)
      putBytes(keys[i], randomValue());
   remove(lists[2]);
   putBytes(lists[3], "bytes where a root list was");
   putList(lists[4], {leaves[7], leaves[6], nullptr, nullptr, leaves[5]});
   putList(becomesList, {nullptr, leaves[3]});
   REQUIRE(model.size() > 13'000);
   compareAll();

   // Through changes kept aside: they answer for the keys they name, also
   // where the tree has a root list; any other key is the exact read.
   st::delta                                         changes;
   std::map<std::string, std::optional<std::string>> pending;
   auto                                              set = [&](const std::string& key, std::optional<std::string> v)
   {
      if (v)
         changes.put(span(key), span(*v));
      else
         changes.erase(span(key));
      pending[key] = std::move(v);
   };
   set(lists[0], std::nullopt);                     // removed over a root list
   set(lists[1], std::string("bytes over a list"));  // bytes over a root list
   for (int i = 0; i < 500; ++i)
   {
      set(keys[below(keys.size())], std::nullopt);
      set(keys[below(keys.size())], random(below(80)));
      set(random(1 + below(12)), random(below(80)));
   }
   REQUIRE(!pending.contains(becomesList));  // a root list over bytes, not named
   REQUIRE(!pending.contains(lists[4]));
   auto through = [&](const std::string& key)
   {
      for (st::read_session* s : {r.get(), static_cast<st::read_session*>(w.get())})
      {
         std::vector<char> v(stale.begin(), stale.end());
         const bool        found = s->get(root, changes, span(key), &v);
         const bool        there = s->get(root, changes, span(key), nullptr);
         Answer            want  = cursor(*s, key, true, false);
         if (auto it = pending.find(key); it != pending.end())
            want = {it->second.has_value(), it->second.value_or(stale), staleRoots};
         if (found != want.found || there != want.found ||
             std::string_view(v.data(), v.size()) != want.value)
            FAIL("the exact read through changes differs at key " << name(key));
         ++compared;
      }
   };
   for (const auto& key : used)
      through(key);
   for (const auto& [key, v] : pending)
      through(key);
   INFO(compared);
   CHECK(compared > 1'000'000);
}

TEST_CASE("psitri write sessions read their own pending changes in every direction",
          "[storage][psitri][pending]")
{
   // A write session keeps its changes aside and folds them into the trees
   // only when a revision is asked for. Every read has to see them anyway:
   // point reads, both seek directions and prefix maxima, through nested
   // sessions that commit or are abandoned, and across a fold that happens
   // while nested sessions are still open. A std::map per nesting level is the
   // reference.
   using Model = std::map<std::string, std::string>;
   SharedDatabase shared(directory("pending"), config, psibase::storage::open_mode::create_new);
   auto           writer = shared.createWriter();
   std::mt19937   rng(20261122);
   auto           randomKey = [&]
   {
      // Short keys over a small alphabet, so prefixes and neighbours collide.
      std::string key(1 + rng() % 3, 'a');
      for (auto& c : key)
         c = char('a' + rng() % 4);
      return key;
   };
   auto check = [&](Database& db, DbId id, const Model& model)
   {
      for (int i = 0; i < 12; ++i)
      {
         const auto key = randomKey();
         {
            auto it = model.find(key);
            REQUIRE(value(db, id, key) == (it == model.end() ? "<missing>" : it->second));
            REQUIRE(db.kvContains(id, span(key)) == (it != model.end()));
         }
         {
            auto found = db.kvGreaterEqualRaw(id, span(key), 0);
            auto it    = model.lower_bound(key);
            REQUIRE(bool(found) == (it != model.end()));
            if (found)
            {
               REQUIRE(std::string(found->key.begin(), found->key.end()) == it->first);
               REQUIRE(std::string(found->value.begin(), found->value.end()) == it->second);
            }
         }
         {
            auto found = db.kvLessThanRaw(id, span(key), 0);
            auto it    = model.lower_bound(key);
            REQUIRE(bool(found) == (it != model.begin()));
            if (found)
            {
               --it;
               REQUIRE(std::string(found->key.begin(), found->key.end()) == it->first);
               REQUIRE(std::string(found->value.begin(), found->value.end()) == it->second);
            }
         }
         {
            const auto prefix = key.substr(0, 1);
            auto       found  = db.kvMaxRaw(id, span(prefix));
            auto       it     = model.lower_bound(std::string(1, char(prefix[0] + 1)));
            const bool expect = it != model.begin() && std::prev(it)->first.starts_with(prefix);
            REQUIRE(bool(found) == expect);
            if (found)
               REQUIRE(std::string(found->key.begin(), found->key.end()) == std::prev(it)->first);
         }
      }
   };
   const DbId       ids[] = {DbId::service, DbId::native, DbId::writeOnly};
   ConstRevisionPtr base  = shared.emptyRevision();
   std::array<Model, 3> committed;
   for (unsigned block = 1; block <= 12; ++block)
   {
      Database                          db(shared, base);
      std::vector<Database::Session>    sessions;
      std::vector<std::array<Model, 3>> levels{committed};
      sessions.push_back(db.startWrite(writer));
      // A revision taken while sessions are open, and what it has to hold.
      std::vector<std::pair<ConstRevisionPtr, std::array<Model, 3>>> taken;
      for (int step = 0; step < 400; ++step)
      {
         const auto which = rng() % 3;
         const auto roll  = rng() % 100;
         auto&      model = levels.back()[which];
         if (roll < 55)
         {
            const auto key = randomKey();
            const auto v   = "b" + std::to_string(block) + "s" + std::to_string(step);
            put(db, ids[which], v, key);
            model[key] = v;
         }
         else if (roll < 75)
         {
            const auto key = randomKey();
            db.kvRemoveRaw(ids[which], span(key));
            model.erase(key);
         }
         else if (roll < 83 && levels.size() < 5)
         {
            sessions.push_back(db.startWrite(writer));
            levels.push_back(levels.back());
         }
         else if (roll < 88 && levels.size() > 1)
         {
            // Commit the innermost session into the one around it.
            sessions.back().commit();
            sessions.pop_back();
            levels[levels.size() - 2] = std::move(levels.back());
            levels.pop_back();
         }
         else if (roll < 93 && levels.size() > 1)
         {
            sessions.pop_back();  // abandoned
            levels.pop_back();
         }
         else if (roll < 96)
            taken.emplace_back(db.getModifiedRevision(), levels.back());
         check(db, ids[which], levels.back()[which]);
      }
      while (levels.size() > 1)
      {
         sessions.pop_back();
         levels.pop_back();
      }
      for (unsigned i = 0; i < 3; ++i)
         check(db, ids[i], levels.back()[i]);
      // Revisions taken part-way are trees of their own: later writes and
      // rollbacks of the session they came from do not show in them.
      for (auto& [revision, models] : taken)
      {
         Database snapshot(shared, revision);
         auto     reading = snapshot.startRead();
         for (unsigned i = 0; i < 3; ++i)
            check(snapshot, ids[i], models[i]);
      }
      if (block % 3 == 0)
      {
         sessions.clear();  // an abandoned block leaves nothing behind
         Database again(shared, base);
         auto     reading = again.startRead();
         for (unsigned i = 0; i < 3; ++i)
            check(again, ids[i], committed[i]);
      }
      else
      {
         base      = sessions.back().writeRevision(blockId(block));
         committed = levels.back();
         sessions.clear();
         Database again(shared, base);
         auto     reading = again.startRead();
         for (unsigned i = 0; i < 3; ++i)
            check(again, ids[i], committed[i]);
      }
   }
}


TEST_CASE("rows whose keys branch at every byte, as deep as a service's longest key",
          "[storage][psitri][pending][deep-keys]")
{
   // A service's key is 128 bytes at most (maxKeySize), and the tree of the
   // chain's databases has the byte of the database before it: 129 bytes.
   // The rows a^i b for every i < 128, with a^128, branch at every one of
   // their bytes, and a row of another database branches from them at the
   // first: 129 levels. The changes of a block (psitri::delta_store) had
   // room for the path to a key 128 levels down and wrote on past it
   // (gofractally/psitri#59): where a key that deep was put again or
   // removed, and in every search through the changes.
   //
   // The rows come from one transaction of the block after another (a
   // nested session each: the block has one set of changes, and no one
   // transaction makes it as deep as it gets). Each is followed by every
   // read there is, through the changes; then the block is written, and
   // what is stored is what was read.
   SharedDatabase    shared(directory("deep-keys"), config, psibase::storage::open_mode::create_new);
   auto              writer = shared.createWriter();
   const std::size_t n      = 128;
   std::vector<std::string> keys;
   for (std::size_t i = 0; i < n; ++i)
      keys.push_back(std::string(i, 'a') + 'b');
   keys.push_back(std::string(n, 'a'));
   const std::string                  deepest = keys.back();
   std::map<std::string, std::string> expected;

   const auto found = [](const std::optional<Database::KVResult>& result)
   {
      return result ? std::string(result->key.begin(), result->key.end()) : std::string("<nothing>");
   };
   const auto name = [](const std::string& key)
   {
      const auto as = key.find_first_not_of('a');
      return "a^" + std::to_string(as == key.npos ? key.size() : as) +
             (as == key.npos ? std::string() : key.substr(as));
   };
   const auto check = [&](Database& db, const char* when)
   {
      INFO(when);
      std::string wrong;  // the first read that differs
      const auto  differs = [&](bool it_does, const char* what, const std::string& key)
      {
         if (it_does && wrong.empty())
            wrong = std::string(what) + " " + name(key);
      };
      for (const auto& key : keys)
      {
         const auto row = expected.find(key);
         differs(value(db, DbId::service, key) == "<missing>" ? row != expected.end()
                                                              : row == expected.end() ||
                                                                    value(db, DbId::service, key) != row->second,
                 "the row", key);
         const auto at = expected.lower_bound(key);
         differs(found(db.kvGreaterEqualRaw(DbId::service, span(key), 0)) !=
                     (at == expected.end() ? "<nothing>" : at->first),
                 "the first row at or after", key);
         differs(found(db.kvLessThanRaw(DbId::service, span(key), 0)) !=
                     (at == expected.begin() ? "<nothing>" : std::prev(at)->first),
                 "the last row before", key);
         // The rows that begin with the key, which is a^i for the deepest
         // alone and a row by itself for the others
         const auto last = expected.lower_bound(key + '\xff');
         differs(found(db.kvMaxRaw(DbId::service, span(key))) !=
                     (last == expected.begin() || !std::prev(last)->first.starts_with(key)
                          ? "<nothing>"
                          : std::prev(last)->first),
                 "the last row that begins with", key);
      }
      CHECK(wrong == "");

      // A walk each way, as a service's table makes it
      std::vector<std::string> rows, forward, backward;
      for (const auto& [key, v] : expected)
         rows.push_back(key);
      for (auto row = db.kvGreaterEqualRaw(DbId::service, span(""), 0); row && forward.size() <= keys.size();)
      {
         forward.push_back(found(row));
         auto next = forward.back();
         next.push_back('\0');
         row = db.kvGreaterEqualRaw(DbId::service, span(next), 0);
      }
      CHECK(forward.size() == rows.size());
      CHECK((forward == rows));
      for (auto row = db.kvMaxRaw(DbId::service, span("")); row && backward.size() <= keys.size();)
      {
         backward.push_back(found(row));
         row = db.kvLessThanRaw(DbId::service, span(backward.back()), 0);
      }
      std::reverse(backward.begin(), backward.end());
      CHECK(backward.size() == rows.size());
      CHECK((backward == rows));
   };

   ConstRevisionPtr stored;
   {
      Database db(shared, shared.emptyRevision());
      auto     block = db.startWrite(writer);
      // Rows of another database in the same tree: the branch at the first byte
      StatusRow status{};
      status.head = BlockInfo{};
      db.kvPut(StatusRow::db, statusKey(), status);
      put(db, DbId::native, "another database", "a row");

      // Three transactions put a third of the rows each, the deepest last
      for (std::size_t part = 0; part < 3; ++part)
      {
         auto tx = db.startWrite(writer);
         for (std::size_t i = part; i < keys.size(); i += 3)
            if (keys[i] != deepest)
            {
               put(db, DbId::service, "put", keys[i]);
               expected[keys[i]] = "put";
            }
         tx.commit();
         check(db, "a third of the rows put");
      }
      {
         auto tx = db.startWrite(writer);
         put(db, DbId::service, "put", deepest);
         expected[deepest] = "put";
         tx.commit();
         check(db, "the deepest row put");
      }
      {
         // A transaction that fails: its removals go with it
         auto tx = db.startWrite(writer);
         for (const auto& key : keys)
            db.kvRemoveRaw(DbId::service, span(key));
         CHECK(found(db.kvGreaterEqualRaw(DbId::service, span(""), 0)) == "<nothing>");
         CHECK(found(db.kvMaxRaw(DbId::service, span(""))) == "<nothing>");
      }
      check(db, "the removals of a failed transaction gone");
      {
         auto tx = db.startWrite(writer);
         for (const auto& key : keys)
         {
            put(db, DbId::service, "put again", key);
            expected[key] = "put again";
         }
         tx.commit();
         check(db, "every row put again");
      }
      {
         auto tx = db.startWrite(writer);
         db.kvRemoveRaw(DbId::service, span(deepest));
         expected.erase(deepest);
         tx.commit();
         check(db, "the deepest row removed");
      }
      {
         auto tx = db.startWrite(writer);
         for (std::size_t i = 0; i < keys.size(); i += 3)
         {
            db.kvRemoveRaw(DbId::service, span(keys[i]));
            expected.erase(keys[i]);
         }
         put(db, DbId::service, "put back", deepest);
         expected[deepest] = "put back";
         tx.commit();
         check(db, "every third row removed, the deepest put back");
      }
      stored = block.writeRevision(blockId(1));
   }
   // The tree has what the block read
   Database read(shared, stored);
   auto     reading = read.startRead();
   check(read, "stored");
   CHECK(value(read, DbId::native, "a row") == "another database");
}

TEST_CASE("ordered searches agree with a plain model through removals kept aside",
          "[storage][psitri][pending][model]")
{
   // The search for the first row at or after a key, for the last row before
   // one and for the last row of a prefix, with every length of matched
   // prefix, against a std::map: a million operations and more of a seeded
   // stream of puts, removals, takes from either end of a prefix (the search
   // for the row there and its removal, over and over: a run of removals in
   // front of the next search), whole prefixes removed, nested sessions that
   // commit or are abandoned, folds while they are open, and blocks that are
   // written or abandoned. Seven databases at once, three of them in one
   // tree: there the keys of `native` follow those of `service` and those of
   // `blockLog` follow `native`'s, as a service's rows follow another's. The
   // others are a tree each: writeOnly and the three events databases.
   //
   // A search may answer nothing but what the model answers. What it costs
   // to step over removals is not this case's business
   // (packages/psibase_tests/test/test_removed_rows.cpp prints that).
   //
   // The stream runs three times: as the node has it, where a search that
   // stepped over removals is remembered once it went far (storage::walked);
   // with every search remembered; and with every search remembered and room
   // for two stretches a tree, so that they are dropped and made all the
   // time.
   //
   // PSIBASE_SEARCH_MODEL_SEED and PSIBASE_SEARCH_MODEL_OPERATIONS choose
   // another stream and another length; a failure names the seed.
   using Model          = std::map<std::string, std::string>;
   std::uint64_t seed   = 20261212;
   std::uint64_t wanted = 1'000'000;
   if (const char* s = std::getenv("PSIBASE_SEARCH_MODEL_SEED"))
      seed = std::strtoull(s, nullptr, 10);
   if (const char* s = std::getenv("PSIBASE_SEARCH_MODEL_OPERATIONS"))
      wanted = std::strtoull(s, nullptr, 10);
   SharedDatabase  shared(directory("search-model"), config,
                          psibase::storage::open_mode::create_new);
   auto            writer = shared.createWriter();
   std::mt19937_64 rng(seed);
   auto            below = [&](std::uint64_t n) { return static_cast<unsigned>(rng() % n); };

   // service, native and blockLog are one tree; the others a tree each
   const DbId    ids[]   = {DbId::service, DbId::native, DbId::blockLog, DbId::writeOnly,
                            DbId::events1, DbId::events2,  DbId::events3};
   constexpr int numIds  = 7;
   constexpr int native  = 1;
   // Keys of no to four bytes out of five, 0x00 and 0xff among them: 781
   // keys, so that every key has neighbours, is a prefix of others, is hit
   // again and again, and prefixes end in 0xff. (The keys of `native` begin
   // with a letter, clear of the rows the node keeps there.)
   const char alphabet[] = {'\x00', '\x01', 'm', '\xfe', '\xff'};
   auto       randomKey  = [&](int which, unsigned longest = 4)
   {
      std::string key(below(longest + 1), '\0');
      for (auto& c : key)
         c = alphabet[below(5)];
      return which == native ? "k" + key : key;
   };
   // What a search starts from: a key as above, or one of the ends
   auto searchKey = [&](int which)
   {
      switch (below(16))
      {
         case 0:  return std::string();
         case 1:  return std::string(6, '\xff');
         case 2:  return randomKey(which).substr(0, 1);
         default: return randomKey(which);
      }
   };
   auto hex = [](std::string_view s)
   {
      std::string result = "'";
      for (unsigned char c : s)
      {
         result += "0123456789abcdef"[c >> 4];
         result += "0123456789abcdef"[c & 15];
      }
      return result + "'";
   };
   // The first key after every key that begins with `prefix`; empty if there is none
   auto prefixEnd = [](std::string prefix)
   {
      while (!prefix.empty() && static_cast<unsigned char>(prefix.back()) == 0xff)
         prefix.pop_back();
      if (!prefix.empty())
         ++prefix.back();
      return prefix;
   };

   std::uint64_t block = 0, step = 0;
   const char*   pass  = "";
   std::uint64_t puts = 0, removes = 0, searches = 0, opened = 0, committed = 0, abandoned = 0,
                 folds = 0, written = 0, dropped = 0;
   // The key a search found, if the model has that and nothing else there
   auto agree = [&](const char* what, int which, std::string_view key, std::size_t match,
                    const std::optional<Database::KVResult>& found, const Model& model,
                    Model::const_iterator it, bool expected) -> std::optional<std::string>
   {
      ++searches;
      std::optional<std::string> result;
      if (found)
         result.emplace(found->key.begin(), found->key.end());
      const bool same =
          bool(found) == expected &&
          (!found || (*result == it->first &&
                      std::string_view(found->value.data(), found->value.size()) == it->second));
      if (!same)
         FAIL("seed " << seed << ", " << pass << ", block " << block << ", step " << step << ": "
                      << what
                      << " of database " << which << " from " << hex(key) << " matching " << match
                      << " bytes found " << (found ? hex(*result) : "nothing") << ", the model has "
                      << (expected ? hex(it->first) : "nothing") << " (" << model.size()
                      << " rows)");
      return result;
   };
   auto matches = [](const std::string& found, std::string_view key, std::size_t match)
   { return found.size() >= match && !std::memcmp(found.data(), key.data(), match); };
   auto greaterEqual = [&](Database& db, int which, const Model& model, const std::string& key,
                           std::size_t match)
   {
      auto found = db.kvGreaterEqualRaw(ids[which], span(key), match);
      auto it    = model.lower_bound(key);
      return agree("kvGreaterEqual", which, key, match, found, model, it,
                   it != model.end() && matches(it->first, key, match));
   };
   auto lessThan = [&](Database& db, int which, const Model& model, const std::string& key,
                       std::size_t match)
   {
      auto found = db.kvLessThanRaw(ids[which], span(key), match);
      auto it    = model.lower_bound(key);
      bool some  = it != model.begin();
      if (some)
         some = matches((--it)->first, key, match);
      return agree("kvLessThan", which, key, match, found, model, it, some);
   };
   auto max = [&](Database& db, int which, const Model& model, const std::string& prefix)
   {
      auto       found = db.kvMaxRaw(ids[which], span(prefix));
      const auto end   = prefixEnd(prefix);
      auto       it    = end.empty() ? model.end() : model.lower_bound(end);
      bool       some  = it != model.begin();
      if (some)
         some = (--it)->first.starts_with(prefix);
      return agree("kvMax", which, prefix, prefix.size(), found, model, it, some);
   };
   auto search = [&](Database& db, int which, const Model& model)
   {
      const auto key = searchKey(which);
      switch (below(3))
      {
         case 0:  greaterEqual(db, which, model, key, below(key.size() + 1)); break;
         case 1:  lessThan(db, which, model, key, below(key.size() + 1)); break;
         default: max(db, which, model, key.substr(0, below(4)));
      }
   };
   auto remove = [&](Database& db, int which, Model& model, const std::string& key)
   {
      db.kvRemoveRaw(ids[which], span(key));
      model.erase(key);
      ++removes;
   };

   using Models = std::array<Model, numIds>;
   struct Pass
   {
      const char*   name;
      bool          asTheNode;
      std::uint32_t after, capacity;
   };
   auto operations = [&]
   { return puts + removes + searches + opened + committed + abandoned + folds; };
   for (const Pass& limits : {Pass{"as the node has it", true, 0, 0},
                              Pass{"every search remembered", false, 0, 16},
                              Pass{"every search remembered, two stretches a tree", false, 0, 2}})
   {
   pass                  = limits.name;
   const auto before     = operations();
   ConstRevisionPtr base = shared.emptyRevision();
   Models           kept;
   // One Database for all the blocks of a pass: a block that is written
   // leaves it on the new state, one that is abandoned on the old one, and
   // nothing a block's searches remembered may outlive the block.
   Database db(shared, base);
   if (!limits.asTheNode)
      db.testingRemembered(limits.after, limits.capacity);
   while (operations() - before < wanted)
   {
      ++block;
      std::vector<Database::Session> sessions;
      std::vector<Models>            levels{kept};
      sessions.push_back(db.startWrite(writer));
      // Before anything is written a search reads the trees alone
      for (int which = 0; which < numIds; ++which)
         search(db, which, levels.back()[which]);
      const unsigned steps = 500 + below(3000);
      for (step = 1; step <= steps; ++step)
      {
         const int  which = below(numIds);
         const auto roll  = below(1000);
         auto&      model = levels.back()[which];
         if (roll < 300)
         {
            const auto key   = randomKey(which);
            const auto value = "v" + std::to_string(puts);
            db.kvPutRaw(ids[which], span(key), span(value));
            model[key] = value;
            ++puts;
         }
         else if (roll < 480)
            remove(db, which, model, randomKey(which));
         else if (roll < 560)
         {
            // Takes from one end of a prefix, each the search for the row
            // there and its removal
            const bool front  = below(2);
            const auto prefix = randomKey(which, 2);
            for (unsigned n = 1 + below(40); n; --n)
            {
               const auto found = front ? greaterEqual(db, which, model, prefix, prefix.size())
                                        : max(db, which, model, prefix);
               if (!found)
                  break;
               remove(db, which, model, *found);
            }
         }
         else if (roll < 580)
         {
            // Every row of a prefix, from either end
            const auto               prefix = randomKey(which, 2);
            std::vector<std::string> keys;
            for (auto it = model.lower_bound(prefix);
                 it != model.end() && it->first.starts_with(prefix); ++it)
               keys.push_back(it->first);
            if (below(2))
               std::ranges::reverse(keys);
            for (const auto& key : keys)
               remove(db, which, model, key);
         }
         else if (roll < 630 && levels.size() < 5)
         {
            sessions.push_back(db.startWrite(writer));
            levels.push_back(levels.back());
            ++opened;
         }
         else if (roll < 670 && levels.size() > 1)
         {
            sessions.back().commit();
            sessions.pop_back();
            levels[levels.size() - 2] = std::move(levels.back());
            levels.pop_back();
            ++committed;
         }
         else if (roll < 710 && levels.size() > 1)
         {
            sessions.pop_back();
            levels.pop_back();
            ++abandoned;
         }
         else if (roll < 725)
         {
            // The changes become trees, under whatever sessions are open
            db.getModifiedRevision();
            ++folds;
         }
         // What was just changed, and the databases around it
         search(db, which, levels.back()[which]);
         for (int i = 0; i < 2; ++i)
         {
            const int other = below(numIds);
            search(db, other, levels.back()[other]);
         }
      }
      step = steps + 1;
      while (levels.size() > 1)
      {
         if (below(2))
         {
            sessions.back().commit();
            levels[levels.size() - 2] = std::move(levels.back());
            ++committed;
         }
         else
            ++abandoned;
         sessions.pop_back();
         levels.pop_back();
         for (int which = 0; which < numIds; ++which)
            search(db, which, levels.back()[which]);
      }
      if (below(4) == 0)
      {
         sessions.clear();  // an abandoned block leaves nothing behind
         ++dropped;
      }
      else
      {
         base = sessions.back().writeRevision(blockId(static_cast<std::uint32_t>(block)));
         kept = std::move(levels.back());
         sessions.clear();
         ++written;
      }
      Database again(shared, base);
      auto     reading = again.startRead();
      for (int which = 0; which < numIds; ++which)
         for (int i = 0; i < 8; ++i)
            search(again, which, kept[which]);
   }
   }
   std::printf("search model: seed %llu, three passes: %llu searches, %llu puts, %llu removals,"
               " nested sessions %llu opened %llu committed %llu abandoned, %llu folds, blocks %llu"
               " written %llu abandoned\n",
               static_cast<unsigned long long>(seed), static_cast<unsigned long long>(searches),
               static_cast<unsigned long long>(puts), static_cast<unsigned long long>(removes),
               static_cast<unsigned long long>(opened), static_cast<unsigned long long>(committed),
               static_cast<unsigned long long>(abandoned), static_cast<unsigned long long>(folds),
               static_cast<unsigned long long>(written), static_cast<unsigned long long>(dropped));
   CHECK(operations() >= 3 * wanted);
   CHECK(searches >= wanted);
   CHECK(removes > 0);
   CHECK(abandoned > 0);
   CHECK(folds > 0);
}

TEST_CASE("a tree replaced or edited in place takes what its searches remembered with it",
          "[storage][psitri][pending][walked]")
{
   // The searches through a tree's changes remember the stretches of keys
   // they found nothing in (storage::walked). A put inside one and an
   // abandoned nested session are in the stream of the model case above.
   // Here the three ways a tree changes under its changes without a put:
   // the history index adopted (adoptRoot), an events database adopted
   // (adoptEvents), and the light tree edited in place (setPrevAuthServices).
   // After each a search has to find the rows that came with it.
   SharedDatabase shared(directory("walked"), config, psibase::storage::open_mode::create_new);
   auto           writer = shared.createWriter();
   auto           first  = [](Database& db, DbId id, std::string_view from)
   {
      auto found = db.kvGreaterEqualRaw(id, span(from), 0);
      return found ? std::string(found->key.begin(), found->key.end()) : std::string("<none>");
   };
   auto before = [](Database& db, DbId id, std::string_view bound)
   {
      auto found = db.kvLessThanRaw(id, span(bound), 0);
      return found ? std::string(found->key.begin(), found->key.end()) : std::string("<none>");
   };
   const std::vector<std::string> rows{"a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9"};
   // A state with rows a1 to a9 and z in two databases, and a light tree
   ConstRevisionPtr base;
   {
      Database db(shared, shared.emptyRevision());
      auto     session = db.startWrite(writer);
      for (DbId id : {DbId::writeOnly, DbId::events1})
      {
         for (const auto& key : rows)
            put(db, id, "old", key);
         put(db, id, "old", "z");
      }
      StatusRow status{};
      status.head = BlockInfo{};
      db.kvPut(StatusRow::db, statusKey(), status);
      base = session.writeRevision(blockId(1));
   }
   // The state after it: a row before them all in both, and a row of `native`
   ConstRevisionPtr next;
   {
      Database db(shared, base);
      auto     session = db.startWrite(writer);
      put(db, DbId::writeOnly, "new", "a0");
      put(db, DbId::events1, "new", "a0");
      put(db, DbId::native, "new", "k1");
      next = session.writeRevision(blockId(2));
   }
   SECTION("what is remembered, as the node has it")
   {
      // A hundred rows r000 to r099 that stand in the tree, one before them
      // and one after
      std::vector<std::string> many;
      for (int i = 0; i < 100; ++i)
         many.push_back("r" + std::to_string(1000 + i).substr(1));
      ConstRevisionPtr standing;
      {
         Database db(shared, base);
         auto     session = db.startWrite(writer);
         for (const auto& key : many)
            put(db, DbId::service, "old", key);
         put(db, DbId::service, "old", "p");
         put(db, DbId::service, "old", "s");
         standing = session.writeRevision(blockId(3));
      }
      Database db(shared, standing);
      {
         auto session = db.startWrite(writer);
         // Three removals stepped over are not worth remembering
         for (int i = 0; i < 3; ++i)
            db.kvRemoveRaw(DbId::service, span(many[i]));
         CHECK(first(db, DbId::service, "r") == "r003");
         CHECK(db.testingRemembered(DbId::service) == 0);
         // a hundred are: nothing from "r" up to "s"
         for (const auto& key : many)
            db.kvRemoveRaw(DbId::service, span(key));
         // (Not when the search is asked from a key longer than a tree
         // takes: the stretch would keep that key, and a search key has no
         // limit of its own. From either side.)
         const std::string tail(psibase::storage::walked::longest, 'z');
         CHECK(first(db, DbId::service, "q" + tail) == "s");
         CHECK(before(db, DbId::service, "r1" + tail) == "p");
         CHECK(db.testingRemembered(DbId::service) == 0);
         CHECK(first(db, DbId::service, "r") == "s");
         CHECK(db.testingRemembered(DbId::service) == 1);
         {
            // A put of such a key inside the stretch: the stretch goes and
            // nothing of the key is kept, nor when a search finds it. (In a
            // nested session that is abandoned: no tree would take the row.)
            auto nested = db.startWrite(writer);
            put(db, DbId::service, "new", "r0" + tail);
            CHECK(db.testingRemembered(DbId::service) == 0);
            CHECK(first(db, DbId::service, "r") == "r0" + tail);
            CHECK(before(db, DbId::service, "s") == "r0" + tail);
            CHECK(db.testingRemembered(DbId::service) == 0);
         }
         // What the nested session forgot is not back with the row gone
         CHECK(db.testingRemembered(DbId::service) == 0);
         CHECK(first(db, DbId::service, "r") == "s");
         CHECK(db.testingRemembered(DbId::service) == 1);
         CHECK(first(db, DbId::service, "r0") == "s");
         CHECK(before(db, DbId::service, "s") == "p");
         CHECK(db.testingRemembered(DbId::service) == 1);
         // A row put inside it splits it, and is found from either side
         put(db, DbId::service, "new", "r050");
         CHECK(db.testingRemembered(DbId::service) == 2);
         CHECK(first(db, DbId::service, "r") == "r050");
         CHECK(before(db, DbId::service, "s") == "r050");
         CHECK(first(db, DbId::service, "r051") == "s");
         {
            // Removed again in a nested session that is abandoned: it is back
            auto nested = db.startWrite(writer);
            db.kvRemoveRaw(DbId::service, span("r050"));
            CHECK(first(db, DbId::service, "r") == "s");
            CHECK(db.testingRemembered(DbId::service) == 1);
         }
         CHECK(first(db, DbId::service, "r") == "r050");
         CHECK(before(db, DbId::service, "s") == "r050");
         // The changes become trees: what was remembered is as true as before
         const auto remembered = db.testingRemembered(DbId::service);
         db.getModifiedRevision();
         CHECK(db.testingRemembered(DbId::service) == remembered);
         put(db, DbId::service, "new", "t");
         CHECK(first(db, DbId::service, "r") == "r050");
         CHECK(first(db, DbId::service, "r051") == "s");
         // Rows that were never in the tree, put and removed after every other
         // row of the database: remembered too, up to the next database's rows
         for (const auto& key : many)
            put(db, DbId::service, "new", "u" + key);
         for (const auto& key : many)
            db.kvRemoveRaw(DbId::service, span("u" + key));
         const auto was = db.testingRemembered(DbId::service);
         CHECK(first(db, DbId::service, "u") == "<none>");
         CHECK(db.testingRemembered(DbId::service) == was + 1);
         CHECK(first(db, DbId::service, "u") == "<none>");
         CHECK(before(db, DbId::service, "v") == "t");
      }
      // The end of the session leaves nothing
      CHECK(db.testingRemembered(DbId::service) == 0);
   }
   // In the rest every search is remembered, so that nine removals are enough
   SECTION("the history index adopted")
   {
      Database db(shared, base);
      auto     session = db.startWrite(writer);
      db.testingRemembered(0, 16);
      db.deferFold(DbId::writeOnly);
      for (const auto& key : rows)
         db.kvRemoveRaw(DbId::writeOnly, span(key));
      // nothing from "a" up to "z", nothing before "z"
      REQUIRE(first(db, DbId::writeOnly, "a") == "z");
      REQUIRE(first(db, DbId::writeOnly, "a") == "z");
      REQUIRE(before(db, DbId::writeOnly, "z") == "<none>");
      REQUIRE(before(db, DbId::writeOnly, "z") == "<none>");
      // The tree of `next` under the same nine removals
      db.adoptRoot(DbId::writeOnly, next);
      CHECK(first(db, DbId::writeOnly, "a") == "a0");
      CHECK(before(db, DbId::writeOnly, "z") == "a0");
   }
   SECTION("an events database adopted")
   {
      Database db(shared, base);
      auto     session = db.startWrite(writer);
      db.testingRemembered(0, 16);
      for (const auto& key : rows)
         db.kvRemoveRaw(DbId::events1, span(key));
      REQUIRE(first(db, DbId::events1, "a") == "z");
      REQUIRE(before(db, DbId::events1, "z") == "<none>");
      // The changes become the tree, which is then replaced by the one of
      // `next`: all ten rows and a0
      db.getModifiedRevision();
      db.adoptEvents(1, next);
      // (through changes again: a search of a tree alone looks nothing up)
      put(db, DbId::events1, "new", "zz");
      CHECK(first(db, DbId::events1, "a") == "a0");
      CHECK(before(db, DbId::events1, "z") == "a9");
   }
   SECTION("the light tree edited in place")
   {
      Database db(shared, base);
      auto     session = db.startWrite(writer);
      db.testingRemembered(0, 16);
      put(db, DbId::prevAuthServices, "old", "a1");
      db.kvRemoveRaw(DbId::prevAuthServices, span("a1"));
      REQUIRE(first(db, DbId::prevAuthServices, "a") == "<none>");
      REQUIRE(before(db, DbId::prevAuthServices, "z") == "<none>");
      // The changes become the tree, and the rows of `next`'s native
      // database are written into it: k1 among them
      db.getModifiedRevision();
      db.setPrevAuthServices(next);
      put(db, DbId::prevAuthServices, "new", "zz");
      CHECK(first(db, DbId::prevAuthServices, "a") == "k1");
      CHECK(before(db, DbId::prevAuthServices, "z") == "k1");
   }
}

namespace
{
   // Where a forward search from `key` is to start: the key itself when no
   // stretch moves it, and "<nothing>" when there is no row at or after it.
   std::string startOf(psibase::storage::walked& w, std::string_view key)
   {
      std::string from(key);
      bool        nothing = false;
      w.forward(from, nothing);
      return nothing ? std::string("<nothing>") : from;
   }
   // The bound a search for the last key before `bound` is to go on below
   std::string belowOf(psibase::storage::walked& w, std::string_view bound)
   {
      std::string below(bound);
      bool        bounded = true;
      w.backward(below, bounded);
      REQUIRE(bounded);
      return below;
   }
   // A search from the bottom of [asked, upper) found `found` or nothing; and
   // one from the top of [lower, asked) (no `asked`: up to the end of the tree)
   void forwardFound(psibase::storage::walked&       w,
                     std::string_view                asked,
                     std::string_view                upper,
                     std::optional<std::string_view> found = {})
   {
      w.forward_found(asked, upper, found ? &*found : nullptr);
   }
   void backwardFound(psibase::storage::walked&       w,
                      std::optional<std::string_view> asked,
                      std::string_view                lower,
                      std::optional<std::string_view> found = {})
   {
      w.backward_found(asked ? &*asked : nullptr, lower, found ? &*found : nullptr);
   }
   // The row `n` of a table: three bytes
   std::string tableRow(char table, unsigned n)
   {
      return std::string{table, static_cast<char>(n >> 8), static_cast<char>(n)};
   }
}  // namespace

TEST_CASE("what a search of a range leaves behind: the stretches of keys with no row",
          "[storage][psitri][pending][walked][range]")
{
   // The rules of storage::walked one by one, with no tree and no search:
   // what a search that found a row or nothing leaves, when a stretch stays as
   // it is, how stretches that overlap become one, what a put takes, and which
   // ends are not kept. The Rust node's walked.rs has the same cases.
   using psibase::storage::walked;
   using namespace std::string_view_literals;
   const std::string nothing = "<nothing>";
   SECTION("a search that found nothing leaves its range and no more")
   {
      // from the bottom
      walked w;
      forwardFound(w, "b", "d");
      CHECK(w.size() == 1);
      // The end of the stretch is the bound, which may be a row: a search
      // goes on AT it, and one that starts there starts there
      CHECK(startOf(w, "b") == "d");
      CHECK(startOf(w, "c") == "d");
      CHECK(startOf(w, "d") == "d");
      CHECK(startOf(w, "a") == "a");
      // and the start is part of it: a search from the top goes on below it
      CHECK(belowOf(w, "d") == "b");
      CHECK(belowOf(w, "c") == "b");
      CHECK(belowOf(w, "b") == "b");
      CHECK(belowOf(w, "e") == "e");
      // With no upper bound: nothing to the end of the tree
      forwardFound(w, "x", "");
      CHECK(startOf(w, "y") == nothing);
      CHECK(startOf(w, "b") == "d");

      // from the top
      walked v;
      backwardFound(v, "d", "b");
      CHECK(v.size() == 1);
      CHECK(startOf(v, "b") == "d");
      CHECK(startOf(v, "a") == "a");
      CHECK(belowOf(v, "d") == "b");
      CHECK(belowOf(v, "e") == "e");
      // With no upper bound: from the lower bound on, not from the start
      backwardFound(v, std::nullopt, "x");
      CHECK(startOf(v, "x") == nothing);
      CHECK(startOf(v, "e") == "e");
      // A range of no keys leaves nothing
      walked u;
      forwardFound(u, "d", "d");
      backwardFound(u, "b", "d");
      CHECK(u.empty());
   }
   SECTION("a search that found a row leaves what lies between it and where it began")
   {
      walked w;
      forwardFound(w, "b", "x", "d");
      CHECK(startOf(w, "b") == "d");
      CHECK(startOf(w, "d") == "d");
      walked v;
      backwardFound(v, "x", "b", "d");
      // from the key after the row up to the bound
      CHECK(startOf(v, "d") == "d");
      CHECK(startOf(v, "d\0"sv) == "x");
      CHECK(belowOf(v, "x") == "d\0"sv);
   }
   SECTION("a stretch that says as much already stays as it is")
   {
      walked w;
      forwardFound(w, "b", "", "x");
      const auto made = w.now();
      // nothing found in ranges inside it, from either end
      forwardFound(w, "c", "e");
      forwardFound(w, "c", "x");
      backwardFound(w, "e", "c");
      backwardFound(w, "x", "b");
      CHECK(w.size() == 1);
      CHECK(startOf(w, "b") == "x");
      CHECK(belowOf(w, "x") == "b");
      // (not changed: a roll back to a point after it was made keeps it)
      w.rollback(made);
      CHECK(w.size() == 1);
   }
   SECTION("stretches that overlap become one and those that touch stay apart")
   {
      {
         // One that begins inside the new one and reaches past its end
         walked w;
         forwardFound(w, "c", "", "x");
         forwardFound(w, "a", "d");
         CHECK(w.size() == 1);
         CHECK(startOf(w, "a") == "x");
      }
      {
         // or has no end
         walked w;
         forwardFound(w, "c", "");
         forwardFound(w, "a", "d");
         CHECK(w.size() == 1);
         CHECK(startOf(w, "a") == nothing);
      }
      {
         // One that begins before the new one and reaches into it
         walked w;
         forwardFound(w, "b", "d");
         backwardFound(w, "f", "c");
         CHECK(w.size() == 1);
         CHECK(startOf(w, "b") == "f");
         CHECK(belowOf(w, "f") == "b");
      }
      {
         // and past its end
         walked w;
         forwardFound(w, "b", "", "x");
         backwardFound(w, "f", "a");
         CHECK(w.size() == 1);
         CHECK(startOf(w, "a") == "x");
      }
      {
         // Every one in between
         walked w;
         forwardFound(w, "b", "c");
         forwardFound(w, "d", "e");
         forwardFound(w, "f", "h");
         CHECK(w.size() == 3);
         backwardFound(w, "g", "a");
         CHECK(w.size() == 1);
         CHECK(startOf(w, "a") == "h");
      }
      {
         // Those that touch stay two, and a search goes from one to the next
         walked w;
         forwardFound(w, "b", "d");
         forwardFound(w, "d", "f");
         backwardFound(w, "b", "a");
         CHECK(w.size() == 3);
         CHECK(startOf(w, "a") == "f");
         CHECK(belowOf(w, "f") == "a");
         // until a search that went through them leaves its own
         forwardFound(w, "a", "f");
         CHECK(w.size() == 1);
      }
   }
   SECTION("a put splits a stretch that ends at a bound as any other")
   {
      walked w;
      forwardFound(w, "b", "d");
      // at the bound: not in the stretch
      w.put(span("d"));
      CHECK(w.size() == 1);
      CHECK(startOf(w, "b") == "d");
      w.put(span("c"));
      CHECK(w.size() == 2);
      CHECK(startOf(w, "b") == "c");
      CHECK(startOf(w, "c") == "c");
      CHECK(startOf(w, "c\0"sv) == "d");
      CHECK(belowOf(w, "d") == "c\0"sv);
      CHECK(belowOf(w, "c") == "b");
      // at its start: what is left begins after the key
      w.put(span("b"));
      CHECK(w.size() == 2);
      CHECK(startOf(w, "b") == "b");
      CHECK(startOf(w, "b\0"sv) == "c");
   }
   SECTION("no end longer than a tree takes is kept")
   {
      const std::string tooLong(walked::longest + 1, 'k');
      const auto        longest = std::string_view(tooLong).substr(0, walked::longest);
      walked            w;
      // a bound is an end as any other
      forwardFound(w, "b", tooLong);
      backwardFound(w, tooLong, "b");
      backwardFound(w, "x", tooLong);
      CHECK(w.empty());
      forwardFound(w, "b", longest);
      CHECK(w.size() == 1);
      // and one that is not kept leaves those it would have taken in
      forwardFound(w, "a", tooLong);
      CHECK(w.size() == 1);
      CHECK(startOf(w, "b") == longest);
   }
}

TEST_CASE("a seek finds a key that agrees on as many bytes as asked, or nothing",
          "[storage][psitri][pending][range]")
{
   // The seeks that take a number of bytes to agree on are the searches of a
   // range: get_greater_equal(key, n) the first key from `key` up to the end
   // of the prefix key[0, n), get_less_than(key, n) the last key from
   // key[0, n) up to `key`. On a tree alone and through changes. The Rust
   // node's storage_contract.rs has the same cases.
   namespace st = psibase::storage;
   using namespace std::string_view_literals;
   st::database                        db(directory("agree"), config, st::open_mode::create_new);
   auto                                w = db.start_write_session();
   const std::vector<std::string_view> rows{"a", "ab", "b\xff", "b\xff\xff", "c", "\xff\xff"};
   st::shared_root                     tree;
   for (auto key : rows)
      w->upsert(tree, span(key), span(key));
   // The same rows as changes over no tree, and as changes that put half of
   // them and remove rows the tree has between them
   st::delta all;
   for (auto key : rows)
      all.put(span(key), span(key));
   st::shared_root under;
   st::delta       some;
   for (std::string_view key : {"a", "aa", "b", "b\xff\xff", "bz", "\xff\xff", "\xff\xff\xff"})
      w->upsert(under, span(key), span(key));
   for (std::string_view key : {"ab", "b\xff", "c"})
      some.put(span(key), span(key));
   for (std::string_view key : {"aa", "b", "bz", "\xff\xff\xff"})
      some.erase(span(key));
   struct View
   {
      const char*            what;
      const st::shared_root* root;
      const st::delta*       changes;
   };
   const st::shared_root noTree;
   const std::string     nothing = "<nothing>";
   for (const View& view : {View{"a tree", &tree, nullptr}, View{"changes", &noTree, &all},
                            View{"a tree under changes", &under, &some}})
   {
      INFO(view.what);
      auto ge = [&](std::string_view key, std::size_t n)
      {
         std::vector<char> k;
         const bool        found =
             view.changes
                 ? w->get_greater_equal(*view.root, *view.changes, span(key), n, &k, nullptr)
                 : w->get_greater_equal(*view.root, span(key), n, &k, nullptr);
         return found ? std::string(k.begin(), k.end()) : nothing;
      };
      auto lt = [&](std::string_view key, std::size_t n)
      {
         std::vector<char> k;
         const bool        found =
             view.changes ? w->get_less_than(*view.root, *view.changes, span(key), n, &k, nullptr)
                          : w->get_less_than(*view.root, span(key), n, &k, nullptr);
         return found ? std::string(k.begin(), k.end()) : nothing;
      };
      // the first key at or after
      CHECK(ge("aa", 0) == "ab");
      CHECK(ge("aa", 1) == "ab");
      CHECK(ge("aa", 2) == nothing);  // ab does not begin with aa
      CHECK(ge("ac", 0) == "b\xff");
      CHECK(ge("ac", 1) == nothing);  // the next key is another prefix's
      CHECK(ge("b", 1) == "b\xff");
      CHECK(ge("b\xff", 2) == "b\xff");
      CHECK(ge("b\xff\x00"sv, 2) == "b\xff\xff");
      CHECK(ge("b\xff\xff\x00"sv, 2) == nothing);  // the prefix ends in 0xff
      CHECK(ge("b\xff\xff\x00"sv, 0) == "c");
      CHECK(ge("d", 0) == "\xff\xff");
      CHECK(ge("\xff", 1) == "\xff\xff");  // a prefix with no end
      CHECK(ge("\xff\xff\x00"sv, 2) == nothing);
      CHECK(ge("a", 2) == nothing);  // more bytes than the key has
      // the last key before
      CHECK(lt("b", 0) == "ab");
      CHECK(lt("b", 1) == nothing);  // no key is less than b and begins with it
      CHECK(lt("ac", 1) == "ab");
      CHECK(lt("ab", 1) == "a");
      CHECK(lt("ab", 2) == nothing);
      CHECK(lt("a", 0) == nothing);  // nothing before the first key
      CHECK(lt("b\xff\xff\xff", 1) == "b\xff\xff");
      CHECK(lt("bz", 1) == nothing);      // the last key before is another prefix's
      CHECK(lt("b\xff", 1) == nothing);   // the last key before is another prefix's
      CHECK(lt("b\xff", 0) == "ab");
      CHECK(lt("\xff\xff\xff", 1) == "\xff\xff");
      CHECK(lt("\xff\xff", 1) == nothing);
      CHECK(lt("\xff\xff", 0) == "c");
      CHECK(lt("", 0) == nothing);  // no key is less than the empty key
      CHECK(lt("b", 2) == nothing);  // more bytes than the key has
   }
   // A seek whose range holds no key searches nothing, and is still a storage
   // call: one made for a request that was cancelled ends as any other does
   auto request = std::make_shared<accounting::Request>([] { return true; });
   accounting::Scope scope(request);
   request->cancel();
   std::vector<char> k;
   CHECK_THROWS_AS(w->get_less_than(tree, span("b"), 1, &k, nullptr), accounting::Cancelled);
   CHECK_THROWS_AS(w->get_less_than(tree, span(""), 0, &k, nullptr), accounting::Cancelled);
   CHECK_THROWS_AS(w->get_greater_equal(tree, span("a"), 2, &k, nullptr), accounting::Cancelled);
   CHECK_THROWS_AS(w->get_less_than(under, some, span("b"), 1, &k, nullptr),
                   accounting::Cancelled);
   CHECK_THROWS_AS(w->get_greater_equal(noTree, all, span("a"), 2, &k, nullptr),
                   accounting::Cancelled);
}

TEST_CASE("the removed rows of the tables around cost a search nothing",
          "[storage][psitri][pending][range]")
{
   // Three tables in a tree, one after another, and changes that remove every
   // row of the first and of the last. A search of the table between them
   // looks at nothing outside that table: the removals around it cost it
   // nothing, with nothing remembered from earlier searches.
   //
   // The measure is the node's own: how often the merged cursor turned to the
   // tree's cursor in a search, which is what makes a search worth
   // remembering (walked::remember_after, 32 turns). Each search is given an
   // empty `walked`, and leaves it empty when it stayed below that. The
   // tables around have 300 rows each: a search that stepped over the
   // removals of one of them turned to the tree at least 300 times. The Rust
   // node's storage_contract.rs has the same case.
   namespace st = psibase::storage;
   using namespace std::string_view_literals;
   st::database    db(directory("around"), config, st::open_mode::create_new);
   auto            w = db.start_write_session();
   st::shared_root tree;
   for (char table : {'a', 'c'})
      for (unsigned n = 0; n < 300; ++n)
         w->upsert(tree, span(tableRow(table, n)), span("row"));
   for (unsigned n = 0; n < 5; ++n)
      w->upsert(tree, span(tableRow('b', n)), span("row"));
   st::delta changes;
   for (char table : {'a', 'c'})
      for (unsigned n = 0; n < 300; ++n)
         changes.erase(span(tableRow(table, n)));
   // The key found, and whether the search went far enough to be remembered.
   // Nothing is remembered before it.
   enum Kind
   {
      greaterEqual,
      lessThan,
      greatest
   };
   using Found               = std::pair<std::string, bool>;
   const std::string nothing = "<nothing>";
   auto              search  = [&](Kind kind, std::size_t n, std::string_view key) -> Found
   {
      st::walked memory;
      REQUIRE(memory.remember_after == 32);
      std::vector<char> k;
      const bool        found =
          kind == greaterEqual
              ? w->get_greater_equal(tree, changes, span(key), n, &k, nullptr, &memory)
              : kind == lessThan
                    ? w->get_less_than(tree, changes, span(key), n, &k, nullptr, &memory)
                    : w->get_max(tree, changes, span(key), &k, nullptr, &memory);
      return {found ? std::string(k.begin(), k.end()) : nothing, !memory.empty()};
   };
   const bool near = false, far = true;

   // The table between has its rows: its first, its last, and the last before
   // its end
   CHECK(search(greaterEqual, 1, "b") == Found{tableRow('b', 0), near});
   CHECK(search(greatest, 0, "b") == Found{tableRow('b', 4), near});
   CHECK(search(lessThan, 0, "c") == Found{tableRow('b', 4), near});
   CHECK(search(lessThan, 1, "b\xff\xff\xff") == Found{tableRow('b', 4), near});
   // The measure measures: the removals of a table that is searched are in
   // the way of that search
   CHECK(search(greaterEqual, 1, "c") == Found{nothing, far});
   CHECK(search(greatest, 0, "a") == Found{nothing, far});

   // The table between has lost its rows too: nothing to find, and the search
   // ends at the table's ends. (Without them the search for its first row
   // goes on over the 300 removals of the table after it, and the searches
   // from its end over those of the table before it.)
   for (unsigned n = 0; n < 5; ++n)
      changes.erase(span(tableRow('b', n)));
   CHECK(search(greaterEqual, 1, "b") == Found{nothing, near});
   CHECK(search(greaterEqual, 1, "b\x00\x02"sv) == Found{nothing, near});
   CHECK(search(greatest, 0, "b") == Found{nothing, near});
   CHECK(search(lessThan, 1, "b\xff\xff\xff") == Found{nothing, near});
   CHECK(search(lessThan, 1, "b\x00\x02"sv) == Found{nothing, near});
   // and a search that is asked for no such end goes on, as it has to
   CHECK(search(greaterEqual, 0, "b") == Found{nothing, far});
   CHECK(search(lessThan, 0, "c") == Found{nothing, far});
}

TEST_CASE("a search over removals of rows the tree never had is remembered",
          "[storage][psitri][pending][range]")
{
   // Rows that were put and removed in the same changes were never in the
   // tree, and a search steps over their removals all the same: in the
   // changes alone, when the tree has no row left in the range to compare
   // them with, so that the tree's cursor is not turned to at all. Such a
   // search is one that went far by the removals it stepped over
   // (merged_cursor::skipped), and is remembered as any other.
   //
   // What is observed: walked::stepped_in_all, the removals the searches given
   // that `walked` stepped over, as the merged cursor counted them. The Rust
   // node's storage_contract.rs has the same case.
   namespace st = psibase::storage;
   st::database db(directory("never"), config, st::open_mode::create_new);
   auto         w = db.start_write_session();
   // A tree with a table before and one after, and no tree at all
   st::shared_root around;
   for (char table : {'a', 'c'})
      for (unsigned n = 0; n < 5; ++n)
         w->upsert(around, span(tableRow(table, n)), span("row"));
   const st::shared_root noTree;
   const unsigned        rows = 500;
   struct View
   {
      const char*            what;
      const st::shared_root* root;
   };
   for (const View& view : {View{"rows around", &around}, View{"no tree", &noTree}})
   {
      INFO(view.what);
      st::delta changes;
      for (unsigned n = 0; n < rows; ++n)
         changes.put(span(tableRow('b', n)), span("row"));
      for (unsigned n = 0; n < rows; ++n)
         changes.erase(span(tableRow('b', n)));
      {
         // from the bottom
         st::walked memory;
         REQUIRE(memory.remember_after == 32);
         auto first = [&]
         {
            return w->get_greater_equal(*view.root, changes, span("b"), 1, nullptr, nullptr,
                                        &memory);
         };
         CHECK(!first());
         CHECK(memory.stepped_in_all() == rows);  // every removal, once
         CHECK(!memory.empty());
         CHECK(!first());
         CHECK(!first());
         CHECK(memory.stepped_in_all() == rows);  // and not again
      }
      {
         // from the top
         st::walked memory;
         auto       last = [&]
         { return w->get_max(*view.root, changes, span("b"), nullptr, nullptr, &memory); };
         CHECK(!last());
         CHECK(memory.stepped_in_all() == rows);
         CHECK(!memory.empty());
         CHECK(!last());
         CHECK(!w->get_less_than(*view.root, changes, span("b\xff\xff\xff"), 1, nullptr, nullptr,
                                 &memory));
         CHECK(memory.stepped_in_all() == rows);  // and not again
      }
      // A few removals are not worth it
      st::delta few;
      for (unsigned n = 0; n < 5; ++n)
      {
         few.put(span(tableRow('b', n)), span("row"));
         few.erase(span(tableRow('b', n)));
      }
      st::walked memory;
      CHECK(!w->get_greater_equal(*view.root, few, span("b"), 1, nullptr, nullptr, &memory));
      CHECK(memory.stepped_in_all() == 5u);
      CHECK(memory.empty());
   }
   {
      // A stretch that begins with the empty key: a search from the top that
      // comes to it has nothing left to search. (The empty key as a bound
      // would be no bound to the cursor, which then finds the row above.)
      st::delta changes;
      for (unsigned n = 0; n < rows; ++n)
         changes.put(span(tableRow('b', n)), span("row"));
      for (unsigned n = 0; n < rows; ++n)
         changes.erase(span(tableRow('b', n)));
      changes.put(span("c"), span("row"));
      st::walked memory;
      auto       before = [&]
      { return w->get_less_than(noTree, changes, span("c"), 0, nullptr, nullptr, &memory); };
      CHECK(!before());
      CHECK(memory.stepped_in_all() == rows);
      CHECK(memory.size() == 1);
      CHECK(!before());
      CHECK(!w->get_less_than(noTree, changes, span("b"), 0, nullptr, nullptr, &memory));
      CHECK(memory.stepped_in_all() == rows);  // and not again
      CHECK(w->get_max(noTree, changes, {}, nullptr, nullptr, &memory));
   }
}

TEST_CASE("the node gives a search the bytes its caller wants agreed on",
          "[storage][psitri][pending][range]")
{
   // kvGreaterEqual and kvLessThan with a match size, and kvMax, as a service
   // calls them: the search is given the range that follows from the match
   // size (with the byte of the database before the key), so that the
   // removed rows of the tables around the one searched are not looked at.
   // The measure: such a search goes nowhere far, and leaves nothing to be
   // remembered; one that is asked for no bytes goes over the removals to
   // the end of the database, and is remembered.
   SharedDatabase   shared(directory("match"), config, psibase::storage::open_mode::create_new);
   auto             writer = shared.createWriter();
   const unsigned   rows   = 100;
   ConstRevisionPtr base;
   {
      Database db(shared, shared.emptyRevision());
      auto     session = db.startWrite(writer);
      for (char table : {'a', 'c'})
         for (unsigned n = 0; n < rows; ++n)
            put(db, DbId::service, "row", tableRow(table, n));
      StatusRow status{};
      status.head = BlockInfo{};
      db.kvPut(StatusRow::db, statusKey(), status);
      base = session.writeRevision(blockId(1));
   }
   Database db(shared, base);
   auto     session = db.startWrite(writer);
   for (char table : {'a', 'c'})
      for (unsigned n = 0; n < rows; ++n)
         db.kvRemoveRaw(DbId::service, span(tableRow(table, n)));
   REQUIRE(db.testingRemembered(DbId::service) == 0);
   // The table between, which has no row
   CHECK(!db.kvGreaterEqualRaw(DbId::service, span("b"), 1));
   CHECK(!db.kvLessThanRaw(DbId::service, span("b\xff\xff\xff"), 1));
   CHECK(!db.kvMaxRaw(DbId::service, span("b")));
   CHECK(db.testingRemembered(DbId::service) == 0);
   // and with a row
   put(db, DbId::service, "row", tableRow('b', 7));
   const auto found = [](const std::optional<Database::KVResult>& result)
   {
      return result ? std::string(result->key.begin(), result->key.end())
                    : std::string("<nothing>");
   };
   CHECK(found(db.kvGreaterEqualRaw(DbId::service, span("b"), 1)) == tableRow('b', 7));
   CHECK(found(db.kvLessThanRaw(DbId::service, span("b\xff\xff\xff"), 1)) == tableRow('b', 7));
   CHECK(found(db.kvMaxRaw(DbId::service, span("b"))) == tableRow('b', 7));
   CHECK(found(db.kvGreaterEqualRaw(DbId::service, span(tableRow('b', 8)), 1)) == "<nothing>");
   CHECK(found(db.kvLessThanRaw(DbId::service, span(tableRow('b', 7)), 1)) == "<nothing>");
   CHECK(db.testingRemembered(DbId::service) == 0);
   // More bytes than the key has: nothing, whatever their number
   for (std::size_t match : {std::size_t{2}, std::size_t{4}, ~std::size_t{0}})
   {
      CHECK(found(db.kvGreaterEqualRaw(DbId::service, span("b"), match)) == "<nothing>");
      CHECK(found(db.kvLessThanRaw(DbId::service, span("c"), match)) == "<nothing>");
   }
   // Asked for no bytes, the same searches go on over the removals of the
   // table after it and of the table before it
   CHECK(found(db.kvGreaterEqualRaw(DbId::service, span(tableRow('b', 8)), 0)) == "<nothing>");
   CHECK(db.testingRemembered(DbId::service) == 1);
   CHECK(found(db.kvLessThanRaw(DbId::service, span(tableRow('b', 7)), 0)) == "<nothing>");
   CHECK(db.testingRemembered(DbId::service) == 2);
}

TEST_CASE("a queue filled and emptied in one block is not searched from its start each time",
          "[storage][psitri][pending][range]")
{
   // A queue filled and emptied in the same changes: 500 rows put, then the
   // first row searched for and removed until none is left. Each search has
   // the removals of the rows taken before it in front of the row it finds.
   // With what the searches remember they step over about two removals for a
   // row taken (996 in all here: the first 32 searches are not yet
   // remembered, and each one after steps over the one row taken since);
   // without, over all that were taken before, and the last search over all
   // 500: 125,250. From the back the same. The Rust node's
   // storage_contract.rs has the same case.
   namespace st = psibase::storage;
   st::database    db(directory("queue"), config, st::open_mode::create_new);
   auto            w = db.start_write_session();
   st::shared_root around;
   for (char table : {'a', 'c'})
      for (unsigned n = 0; n < 5; ++n)
         w->upsert(around, span(tableRow(table, n)), span("row"));
   const st::shared_root noTree;
   const unsigned        rows = 500;
   struct View
   {
      const char*            what;
      const st::shared_root* root;
   };
   for (const View& view : {View{"rows around", &around}, View{"no tree", &noTree}})
      for (bool front : {true, false})
      {
         INFO(view.what << (front ? ", from the front" : ", from the back"));
         st::delta changes;
         for (unsigned n = 0; n < rows; ++n)
            changes.put(span(tableRow('b', n)), span("row"));
         st::walked memory;
         unsigned   taken = 0;
         for (;;)
         {
            std::vector<char> key;
            const bool        found =
                front ? w->get_greater_equal(*view.root, changes, span("b"), 1, &key, nullptr,
                                             &memory)
                      : w->get_max(*view.root, changes, span("b"), &key, nullptr, &memory);
            if (!found)
               break;
            REQUIRE(taken < rows);
            REQUIRE(std::string(key.begin(), key.end()) ==
                    tableRow('b', front ? taken : rows - 1 - taken));
            changes.erase(key);
            ++taken;
         }
         CHECK(taken == rows);
         std::printf("queue of %u rows, %s, %s: %llu removals stepped over\n", rows, view.what,
                     front ? "from the front" : "from the back",
                     static_cast<unsigned long long>(memory.stepped_in_all()));
         CHECK(memory.stepped_in_all() <= 4 * rows);
      }
}

TEST_CASE("a fold interrupted at any point leaves every nested session as it was",
          "[storage][psitri][pending][accounting]")
{
   // Asking for a revision folds the pending changes into the trees, one edit
   // per database and per open nested session, and the caller's budget can
   // stop it at any key. Stop it at every possible point in turn; whatever
   // was reached, the session and each nested session must still read as
   // before, through rollbacks and commits alike, and the block must still
   // be writable afterwards.
   using Model = std::map<std::string, std::string>;
   SharedDatabase shared(directory("fold"), config, psibase::storage::open_mode::create_new);
   auto           writer = shared.createWriter();
   const DbId     ids[]  = {DbId::service, DbId::native};
   auto           scan   = [&](Database& db, DbId id)
   {
      Model       result;
      std::string key;
      while (auto found = db.kvGreaterEqualRaw(id, span(key), 0))
      {
         key         = std::string(found->key.begin(), found->key.end());
         result[key] = std::string(found->value.begin(), found->value.end());
         REQUIRE(value(db, id, key) == result[key]);
         key.push_back(0);
      }
      return result;
   };
   bool     interrupted = true;
   unsigned block       = 0;
   for (unsigned stopAt = 1; interrupted && stopAt < 2000; ++stopAt)
   {
      for (bool commitInner : {false, true})
      {
         Database                          db(shared, shared.emptyRevision());
         std::vector<Database::Session>    sessions;
         std::vector<std::array<Model, 2>> levels(1);
         sessions.push_back(db.startWrite(writer));
         for (unsigned level = 0; level < 3; ++level)
         {
            if (level)
            {
               sessions.push_back(db.startWrite(writer));
               levels.push_back(levels.back());
            }
            for (unsigned i = 0; i < 6; ++i)
               for (unsigned which = 0; which < 2; ++which)
               {
                  // Each level adds keys, rewrites some of the level before
                  // and removes one of them.
                  const auto key = "k" + std::to_string((level * 4 + i) % 14);
                  const auto v   = "l" + std::to_string(level) + "i" + std::to_string(i);
                  if (level && i == 0)
                  {
                     db.kvRemoveRaw(ids[which], span(key));
                     levels.back()[which].erase(key);
                  }
                  else
                  {
                     put(db, ids[which], v, key);
                     levels.back()[which][key] = v;
                  }
               }
         }
         unsigned checks = 0;
         bool     threw  = false;
         {
            auto request = std::make_shared<accounting::Request>(
                [&] { return ++checks < stopAt; }, std::chrono::microseconds{0});
            try
            {
               accounting::Scope scope(request);  // entering checks the budget too
               db.getModifiedRevision();
            }
            catch (const accounting::Cancelled&)
            {
               threw = true;
            }
         }
         interrupted = threw;
         for (unsigned which = 0; which < 2; ++which)
            REQUIRE(scan(db, ids[which]) == levels[2][which]);
         if (commitInner)
         {
            sessions.back().commit();
            levels[1] = levels[2];
         }
         sessions.pop_back();
         levels.pop_back();
         for (unsigned which = 0; which < 2; ++which)
            REQUIRE(scan(db, ids[which]) == levels[1][which]);
         // Leave the middle session the other way round.
         if (!commitInner)
         {
            sessions.back().commit();
            levels[0] = levels[1];
         }
         sessions.pop_back();
         levels.pop_back();
         for (unsigned which = 0; which < 2; ++which)
            REQUIRE(scan(db, ids[which]) == levels[0][which]);
         auto written = sessions.back().writeRevision(blockId(++block));
         sessions.clear();
         Database again(shared, written);
         auto     reading = again.startRead();
         for (unsigned which = 0; which < 2; ++which)
            REQUIRE(scan(again, ids[which]) == levels[0][which]);
      }
   }
   // The loop ended because a fold ran to completion, not because it gave up.
   REQUIRE_FALSE(interrupted);
}

TEST_CASE("a section holds the write lock: the next writer waits and sees what it committed",
          "[storage][psitri]")
{
   // gofractally/psibase#2276. A section that may write holds the
   // node-local databases' write lock from its start to its commit, so a
   // second writer starts on what the first one published, a commit is
   // never refused because of another writer, and callbacks run once.
   SharedDatabase    shared(directory("occ"), config, psibase::storage::open_mode::create_new);
   DatabaseCallbacks callbacks;
   std::atomic<unsigned> called{0};
   callbacks.nextTransaction = [&] { ++called; };
   shared.setCallbacks(&callbacks);
   Sockets            sockets(shared);
   SocketAutoCloseSet closing;
   Database           first(shared, shared.emptyRevision());
   auto               s1 = first.startWrite(shared.createWriter());
   first.checkoutSubjective();
   REQUIRE(value(first, DbId::subjective, "a") == "<missing>");
   put(first, DbId::subjective, "first", "a");
   first.setCallbackFlags(DatabaseCallbacks::nextTransactionFlag);

   std::atomic<bool> started{false}, finished{false};
   std::string       seen;
   std::thread       other(
       [&]
       {
          SocketAutoCloseSet closing2;
          Database           second(shared, shared.emptyRevision());
          auto               s2 = second.startWrite(shared.createWriter());
          started = true;
          second.checkoutSubjective();  // waits for the first section
          seen = value(second, DbId::subjective, "a");
          put(second, DbId::subjective, "second", "b");
          REQUIRE(second.commitSubjective(sockets, closing2));
          finished = true;
       });
   while (!started)
      std::this_thread::yield();
   std::this_thread::sleep_for(std::chrono::milliseconds(50));
   REQUIRE_FALSE(finished);
   // A reader is not held, and sees nothing of the open section.
   {
      Database reader(shared, shared.emptyRevision());
      auto     s3 = reader.startRead();
      REQUIRE(value(reader, DbId::subjective, "a") == "<missing>");
   }
   REQUIRE(called == 0);
   REQUIRE(first.commitSubjective(sockets, closing));
   REQUIRE(called == 1);
   other.join();
   REQUIRE(finished);
   REQUIRE(seen == "first");
   shared.setCallbacks(nullptr);
   auto writer = shared.createWriter();
   auto a      = shared.kvGetSubjective(*writer, DbId::subjective, span("a"));
   auto b      = shared.kvGetSubjective(*writer, DbId::subjective, span("b"));
   REQUIRE(a);
   REQUIRE(b);
   REQUIRE(std::string(a->begin(), a->end()) == "first");
   REQUIRE(std::string(b->begin(), b->end()) == "second");
}

TEST_CASE("outside a section reads see what is published and writes are refused",
          "[storage][psitri]")
{
   SharedDatabase     shared(directory("no-section"), config,
                             psibase::storage::open_mode::create_new);
   Sockets            sockets(shared);
   SocketAutoCloseSet closing;
   Database           db(shared, shared.emptyRevision());
   auto               session = db.startWrite(shared.createWriter());
   REQUIRE(value(db, DbId::subjective, "a") == "<missing>");
   REQUIRE_THROWS(put(db, DbId::subjective, "x", "a"));
   db.checkoutSubjective();
   put(db, DbId::subjective, "one", "a");
   REQUIRE(db.commitSubjective(sockets, closing));
   REQUIRE(value(db, DbId::subjective, "a") == "one");
   // A row put natively is seen by the next read: there is no snapshot to
   // go stale.
   auto writer = shared.createWriter();
   shared.kvPutSubjective(*writer, DbId::subjective, span("a"), span("two"));
   REQUIRE(value(db, DbId::subjective, "a") == "two");
}

// The node's records (blockConfirm, producerChange, firstBlock,
// deltaReveal): in the node-local tree under their own bytes, written by native code only, read
// through a database as they are published, inside a section or not.
TEST_CASE("the record databases are written by native code and read through a database",
          "[storage][psitri]")
{
   SharedDatabase     shared(directory("node-records"), config,
                             psibase::storage::open_mode::create_new);
   Sockets            sockets(shared);
   SocketAutoCloseSet closing;
   Database           db(shared, shared.emptyRevision());
   auto               session = db.startWrite(shared.createWriter());
   auto               writer  = shared.createWriter();
   auto key = [](std::uint32_t n)
   {
      return std::string{static_cast<char>(n >> 24), static_cast<char>(n >> 16),
                         static_cast<char>(n >> 8), static_cast<char>(n)};
   };

   for (DbId record :
        {DbId::blockConfirm, DbId::producerChange, DbId::firstBlock, DbId::deltaReveal})
   {
      REQUIRE(value(db, record, key(2)) == "<missing>");
      // no database session writes them, in a section or out of one
      REQUIRE_THROWS(put(db, record, "x", key(2)));
      REQUIRE_THROWS(db.kvRemoveRaw(record, span(key(2))));
      db.checkoutSubjective();
      REQUIRE_THROWS(put(db, record, "x", key(2)));
      db.abortSubjective();
   }

   shared.kvPutSubjective(*writer, DbId::blockConfirm, span(key(7)), span("seven"));
   shared.kvPutSubjective(*writer, DbId::blockConfirm, span(key(300)), span("three hundred"));
   shared.kvPutSubjective(*writer, DbId::producerChange, span(key(5)), span("change"));
   shared.kvPutSubjective(*writer, DbId::firstBlock, span(key(2)), span("first"));
   shared.kvPutSubjective(*writer, DbId::deltaReveal, span(key(7)), span("reveal"));
   // a row of a neighbour in the tree
   shared.kvPutSubjective(*writer, DbId::nativeSubjective, span(key(7)), span("other"));

   REQUIRE(value(db, DbId::blockConfirm, key(7)) == "seven");
   REQUIRE(value(db, DbId::producerChange, key(5)) == "change");
   REQUIRE(value(db, DbId::firstBlock, key(2)) == "first");
   REQUIRE(value(db, DbId::deltaReveal, key(7)) == "reveal");
   REQUIRE(value(db, DbId::producerChange, key(7)) == "<missing>");
   REQUIRE(value(db, DbId::deltaReveal, key(2)) == "<missing>");

   // in order of block number, and no other database's rows
   {
      auto first = db.kvGreaterEqualRaw(DbId::blockConfirm, {}, 0);
      REQUIRE(first);
      CHECK(std::string(first->key.begin(), first->key.end()) == key(7));
      auto next = db.kvGreaterEqualRaw(DbId::blockConfirm, span(key(8)), 0);
      REQUIRE(next);
      CHECK(std::string(next->key.begin(), next->key.end()) == key(300));
      CHECK(std::string(next->value.begin(), next->value.end()) == "three hundred");
      CHECK(!db.kvGreaterEqualRaw(DbId::blockConfirm, span(key(301)), 0));
      auto newest = db.kvMaxRaw(DbId::blockConfirm, {});
      REQUIRE(newest);
      CHECK(std::string(newest->key.begin(), newest->key.end()) == key(300));
      CHECK(!db.kvGreaterEqualRaw(DbId::firstBlock, span(key(3)), 0));
   }

   // A section reads the records as they are published (the node writes
   // them between sections: a section holds the node-local write lock), and
   // its commit leaves them as they are.
   shared.kvRemoveSubjective(*writer, DbId::blockConfirm, span(key(7)));
   shared.kvPutSubjective(*writer, DbId::blockConfirm, span(key(9)), span("nine"));
   db.checkoutSubjective();
   put(db, DbId::subjective, "one", "a");
   REQUIRE(value(db, DbId::blockConfirm, key(9)) == "nine");
   REQUIRE(value(db, DbId::blockConfirm, key(7)) == "<missing>");
   REQUIRE(db.commitSubjective(sockets, closing));
   REQUIRE(value(db, DbId::subjective, "a") == "one");
   REQUIRE(value(db, DbId::blockConfirm, key(9)) == "nine");
   REQUIRE(value(db, DbId::blockConfirm, key(7)) == "<missing>");
   REQUIRE(value(db, DbId::blockConfirm, key(300)) == "three hundred");
}

TEST_CASE("sections on several threads lose no update and readers are not held",
          "[storage][psitri]")
{
   SharedDatabase     shared(directory("sections"), config, psibase::storage::open_mode::create_new);
   Sockets            sockets(shared);
   constexpr unsigned threads = 6, rounds = 300;
   std::atomic<unsigned>    retries{0};
   std::atomic<bool>        done{false};
   std::vector<std::thread> workers;
   for (unsigned t = 0; t < threads; ++t)
      workers.emplace_back(
          [&, t]
          {
             SocketAutoCloseSet closing;
             Database           db(shared, shared.emptyRevision());
             auto               session = db.startWrite(shared.createWriter());
             for (unsigned i = 0; i < rounds; ++i)
             {
                db.checkoutSubjective();
                for (;;)
                {
                   // One row every thread reads and rewrites, one of its own.
                   auto count = value(db, DbId::subjective, "count");
                   auto next  = std::to_string(count == "<missing>" ? 1 : std::stoul(count) + 1);
                   put(db, DbId::subjective, next, "count");
                   put(db, DbId::subjective, std::to_string(i), "own" + std::to_string(t));
                   if (db.commitSubjective(sockets, closing))
                      break;
                   ++retries;
                }
             }
          });
   // A reader takes no lock: it finishes sections while the writers run.
   unsigned    reads = 0;
   std::thread reader(
       [&]
       {
          Database db(shared, shared.emptyRevision());
          auto     session = db.startRead();
          while (!done)
          {
             (void)value(db, DbId::subjective, "count");
             ++reads;
          }
       });
   for (auto& worker : workers)
      worker.join();
   done = true;
   reader.join();
   auto writer = shared.createWriter();
   auto count  = shared.kvGetSubjective(*writer, DbId::subjective, span("count"));
   REQUIRE(count);
   REQUIRE(std::string(count->begin(), count->end()) == std::to_string(threads * rounds));
   for (unsigned t = 0; t < threads; ++t)
   {
      auto own = shared.kvGetSubjective(*writer, DbId::subjective, span("own" + std::to_string(t)));
      REQUIRE(own);
      REQUIRE(std::string(own->begin(), own->end()) == std::to_string(rounds - 1));
   }
   REQUIRE(reads > 0);
   // A commit is never refused because of another writer.
   REQUIRE(retries == 0);
}

TEST_CASE("psitri subjective writes and queries run beside block publication",
          "[storage][psitri]")
{
   auto path = directory("parallel");
   {
      // Flushed publication is the slow case: subjective work must not queue behind it.
      auto flushed = config;
      flushed.sync = psibase::storage::durability::flush;
      SharedDatabase shared(path, flushed, psibase::storage::open_mode::create_new);
      auto           writer = shared.createWriter();
      auto           first  = revision(shared, writer, blockId(1), blockId(0), "block-1");
      shared.setHead(*writer, first);

      std::atomic<bool>        failed{false};
      std::atomic<unsigned>    queries{0};
      std::atomic<bool>        done{false};
      std::vector<std::thread> threads;
      for (unsigned t = 0; t < 4; ++t)
         threads.emplace_back(
             [&, t]
             {
                // Session-style writers: each keeps its own key in node-local state.
                auto              mine = shared.createWriter();
                const std::string key  = "session-" + std::to_string(t);
                for (unsigned i = 0; i < 150; ++i)
                {
                   const auto text = std::to_string(i);
                   shared.kvPutSubjective(*mine, DbId::nativeSubjective, span(key), span(text));
                   auto got = shared.kvGetSubjective(*mine, DbId::nativeSubjective, span(key));
                   if (!got || std::string(got->begin(), got->end()) != text)
                      failed = true;
                }
             });
      for (unsigned t = 0; t < 4; ++t)
         threads.emplace_back(
             [&]
             {
                // Queries: read consensus state from whatever head is current.
                while (!done)
                {
                   Database db(shared, shared.getHead());
                   auto     session = db.startRead();
                   if (!value(db, DbId::service).starts_with("block-"))
                      failed = true;
                   ++queries;
                }
             });
      for (std::uint32_t block = 2; block <= 40; ++block)
         shared.setHead(*writer, revision(shared, writer, blockId(block), blockId(block - 1),
                                          "block-" + std::to_string(block)));
      for (unsigned t = 0; t < 4; ++t)
         threads[t].join();
      while (queries < 20)
         std::this_thread::yield();
      done = true;
      for (unsigned t = 4; t < 8; ++t)
         threads[t].join();
      REQUIRE_FALSE(failed);
   }
   SharedDatabase reopened(path, config, psibase::storage::open_mode::read_only);
   auto           writer = reopened.createWriter();
   for (unsigned t = 0; t < 4; ++t)
   {
      auto got = reopened.kvGetSubjective(*writer, DbId::nativeSubjective,
                                          span("session-" + std::to_string(t)));
      REQUIRE(got);
      REQUIRE(std::string(got->begin(), got->end()) == "149");
   }
   Database db(reopened, reopened.getHead());
   auto     session = db.startRead();
   REQUIRE(value(db, DbId::service) == "block-40");
}

// Which commits flush (gofractally/psibase#2432, the rule until it is done):
// only the publication that moves the head takes the store's sync mode
// (database-sync). Appending a block to the fork database, the node-local
// root, the head cache and the module cache are published through
// transactions committed with none, whatever the store's mode. The Rust
// node's test of the same rule is only_the_top_root_is_flushed
// (psinode-storage, tests/storage_contract.rs).
TEST_CASE("only the head's publication flushes the store", "[storage][psitri][sync]")
{
   using psibase::storage::durability;
   const struct
   {
      const char* name;
      durability  sync;
   } levels[] = {{"none", durability::none}, {"flush", durability::flush}, {"full", durability::full}};
   for (const auto& level : levels)
   {
      INFO("database-sync " << level.name);
      auto path     = directory(std::string("flush-count-") + level.name);
      auto leveled  = config;
      leveled.sync  = level.sync;
      SharedDatabase shared(path, leveled, psibase::storage::open_mode::create_new);
      auto           writer = shared.createWriter();

      const auto opened = shared.storageCommitFlushes();
      shared.kvPutSubjective(*writer, DbId::nativeSubjective, span("node-local"), span("row"));
      CHECK(shared.storageCommitFlushes() == opened);
      shared.cacheRoot().put(span("module"), span("compiled"));
      CHECK(shared.storageCommitFlushes() == opened);

      auto first = revision(shared, writer, blockId(1), blockId(0), "block-1");
      const auto stored = shared.storageCommitFlushes();
      shared.setHead(*writer, first);
      const auto headed = shared.storageCommitFlushes();
      if (level.sync == durability::none)
      {
         CHECK(stored == opened);
         CHECK(headed == opened);
      }
      else
      {
         // Two store-wide flushes for each publication: the commit flushes its
         // data, stores the root record and flushes again (gofractally/psitri#58
         // asks whether the second flush of the data is needed). When that
         // changes, this is the number that changes.
         CHECK(stored == opened);
         CHECK(headed - stored == 2);
      }
   }
}

// The store as it is on disk (psibase/storageLayout.hpp), read through the
// storage interface with no SharedDatabase: the keys of the fork database, a
// block's three trees, the databases' bytes in them, and the node-local root.
TEST_CASE("the store has the v2 layout", "[storage][psitri][layout]")
{
   namespace layout = psibase::storage::layout;
   auto       path  = directory("layout");
   const auto first = blockId(1), second = blockId(2);
   auto       withByte = [](int byte, std::span<const char> key)
   {
      std::vector<char> result{static_cast<char>(byte)};
      result.insert(result.end(), key.begin(), key.end());
      return result;
   };
   auto idBytes = [](const Checksum256& id)
   {
      layout::BlockIdBytes result;
      std::memcpy(result.data(), id.data(), result.size());
      return result;
   };
   std::vector<char> consensus, header;
   const auto        proofConfig = psio::to_key(WasmConfigRow{}.key(proofWasmConfigTable));
   // the native keys the Rust node's test of the layout names
   // (psinode-native, tests/store_layout.rs: light `00 000600`, objective
   // `02 000100`)
   CHECK(std::ranges::equal(proofConfig, std::vector<char>{0x00, 0x06, 0x00}));
   CHECK(std::ranges::equal(psio::to_key(statusKey()), std::vector<char>{0x00, 0x01, 0x00}));
   {
      SharedDatabase shared(path, config, psibase::storage::open_mode::create_new);
      auto           writer = shared.createWriter();
      shared.kvPutSubjective(*writer, DbId::nativeSubjective, span("node-local"), span("row"));
      auto one = revision(shared, writer, first, blockId(0), "block-1");

      // the second block: on the first, with outgoing auth services (the
      // first block's newest), an event row and one row in each database
      Database db(shared, one);
      auto     session = db.startWrite(writer);
      put(db, DbId::service, "block-2");
      put(db, DbId::writeOnly, "event");
      put(db, DbId::blockLog, "log");
      put(db, DbId::blockProof, "proof");
      // a block goes to the log in its stored form
      // (doc/consensus/block-sections.md, section 11)
      Block logged{};
      logged.header.blockNum = 7;
      logged.header.previous = first;
      logged.transactions.emplace_back(Transaction{});
      logged.subjectiveData.push_back({std::vector<char>(200, 'x')});
      logged.proofs.emplace().push_back({{'p'}});
      db.putBlock(logged);
      REQUIRE(!db.getPrevAuthServices());
      auto base = db.getBaseAuthServices();
      REQUIRE(base);
      db.setPrevAuthServices(base);
      {
         // a set of auth services is read as the `native` database
         auto outgoing = db.getPrevAuthServices();
         REQUIRE(outgoing);
         Database view(shared, outgoing);
         auto     reading = view.startRead();
         CHECK(view.kvGetRaw(DbId::native, proofConfig));
         CHECK(!view.kvGetRaw(DbId::native, psio::to_key(statusKey())));
      }
      StatusRow status{};
      status.head                  = BlockInfo{};
      status.head->header.previous = first;
      status.head->header.blockNum = 2;
      db.kvPut(StatusRow::db, statusKey(), status);
      consensus = psio::to_pssz(status.consensus);
      header    = psio::to_pssz(status.head->header);
      shared.setHead(*writer, session.writeRevision(second));
      // through the node's own interface nothing changed
      Database again(shared, shared.getHead());
      auto     reading = again.startRead();
      CHECK(value(again, DbId::service) == "block-2");
      CHECK(value(again, DbId::writeOnly) == "event");
      CHECK(value(again, DbId::blockLog) == "log");
      CHECK(value(again, DbId::blockProof) == "proof");
      {
         auto row = again.kvGetRaw(DbId::blockLog, psio::to_key(BlockNum{7}));
         REQUIRE(row);
         CHECK((*row)[0] == 1);
         auto parts = storedParts(*row);
         CHECK(parts[1].kind == storedPartDeflate);
         CHECK(parts[2].kind == storedPartPlain);
         auto block = again.getBlock(7);
         REQUIRE(block);
         CHECK(psio::to_pssz(*block) == psio::to_pssz(logged));
         auto header = again.getBlockHeader(7);
         REQUIRE(header);
         CHECK(header->previous == first);
         CHECK(!again.getBlock(8));
         CHECK(!again.getBlockHeader(8));
      }
      CHECK(value(again, DbId::prevAuthServices, std::string_view{proofConfig.data(), proofConfig.size()}) !=
            "<missing>");
      // a scan of one database stops at the database's end
      auto next = again.kvGreaterEqualRaw(DbId::service, span(""), 0);
      REQUIRE(next);
      CHECK(std::string(next->key.begin(), next->key.end()) == "contract");
      CHECK(!again.kvGreaterEqualRaw(DbId::service, span("contract\x01"), 0));
      CHECK(!again.kvLessThanRaw(DbId::native, span(""), 0));
      auto last = again.kvMaxRaw(DbId::service, span(""));
      REQUIRE(last);
      CHECK(std::string(last->key.begin(), last->key.end()) == "contract");
   }
   {
      std::ifstream file(path / "state" / "psibase-storage-format", std::ios::binary);
      CHECK(std::string(std::istreambuf_iterator<char>(file), {}) ==
            "psibase.psitri.big.manifest.v2\n");
   }
   psibase::storage::database raw(path / "state", config, psibase::storage::open_mode::read_write);
   auto                       s   = raw.start_write_session();
   auto                       top = s->get_top_root();
   // the head is the id of the head block
   auto head = s->get(top, layout::headKey);
   REQUIRE(head);
   CHECK(std::ranges::equal(*head, second));
   // every key of the fork database: the head, each block's three parts in
   // the order light, objective, event index, and the identity
   {
      std::vector<std::string> keys;
      std::vector<char>        key;
      while (s->get_greater_equal(top, key, 0, &key, nullptr))
      {
         keys.emplace_back(key.begin(), key.end());
         key.push_back(0);
      }
      auto part = [&](const Checksum256& id, layout::BlockPart p)
      {
         auto k = layout::blockPartKey(idBytes(id), p);
         return std::string(k.begin(), k.end());
      };
      using layout::BlockPart;
      CHECK(keys == std::vector<std::string>{
                        std::string(1, '\0'),
                        part(first, BlockPart::light),
                        part(first, BlockPart::objective),
                        part(first, layout::eventIndex(0)),
                        part(second, BlockPart::light),
                        part(second, BlockPart::objective),
                        part(second, layout::eventIndex(0)),
                        "\xffpsibase-storage-format",
                    });
   }
   // the light tree's keys: block 1 `00 000600`, `02`, `03`; block 2 also
   // `01 000600`
   {
      auto keysOf = [&](const Checksum256& id)
      {
         auto tree = s->get_tree(top, layout::blockPartKey(idBytes(id), layout::BlockPart::light));
         std::vector<std::vector<char>> keys;
         std::vector<char>              key;
         while (s->get_greater_equal(tree, key, 0, &key, nullptr))
         {
            keys.push_back(key);
            key.push_back(0);
         }
         return keys;
      };
      using Keys = std::vector<std::vector<char>>;
      CHECK(keysOf(first) == Keys{{0x00, 0x00, 0x06, 0x00}, {0x02}, {0x03}});
      CHECK(keysOf(second) == Keys{{0x00, 0x00, 0x06, 0x00}, {0x01, 0x00, 0x06, 0x00}, {0x02}, {0x03}});
   }
   // both blocks have an entry: three trees each
   for (const auto& id : {first, second})
   {
      CHECK(s->get_tree(top, layout::blockPartKey(idBytes(id), layout::BlockPart::light)));
      CHECK(s->get_tree(top, layout::blockPartKey(idBytes(id), layout::BlockPart::objective)));
      CHECK(s->get_tree(top, layout::blockPartKey(idBytes(id), layout::eventIndex(0))));
   }
   auto objective =
       s->get_tree(top, layout::blockPartKey(idBytes(second), layout::BlockPart::objective));
   auto events = s->get_tree(top, layout::blockPartKey(idBytes(second), layout::eventIndex(0)));
   auto light  = s->get_tree(top, layout::blockPartKey(idBytes(second), layout::BlockPart::light));
   auto text   = [&](const psibase::storage::shared_root& tree, const std::vector<char>& key)
   {
      auto v = s->get(tree, key);
      return v ? std::string(v->begin(), v->end()) : "<missing>";
   };
   // objective: the DbId, then the key
   CHECK(text(objective, withByte(0x00, span("contract"))) == "block-2");
   CHECK(text(objective, withByte(0x03, span("contract"))) == "log");
   CHECK(text(objective, withByte(0x04, span("contract"))) == "proof");
   CHECK(s->get(objective, withByte(0x02, psio::to_key(statusKey()))));
   CHECK(s->is_empty(objective, span("\x05"), {}));
   CHECK(s->is_empty(objective, span("\x01"), span("\x02")));
   // the event index: a tree of its own, no byte
   CHECK(text(events, withByte('e', span("vent"))) == "<missing>");
   CHECK(s->get(events, span("contract")) == std::vector<char>{'e', 'v', 'e', 'n', 't'});
   // light: 00 the newest auth services, 01 the outgoing ones, 02 the
   // consensus record, 03 the header
   CHECK(s->get(light, withByte(0x00, proofConfig)));
   CHECK(s->get(light, withByte(0x01, proofConfig)));
   CHECK(s->get(light, withByte(0x02, {})) == consensus);
   CHECK(s->get(light, withByte(0x03, {})) == header);
   CHECK(s->is_empty(light, span("\x04"), {}));
   // the first block has no outgoing auth services
   auto firstLight =
       s->get_tree(top, layout::blockPartKey(idBytes(first), layout::BlockPart::light));
   CHECK(s->is_empty(firstLight, span("\x01"), span("\x02")));
   // node-local: the DbId, then the key
   CHECK(text(s->get_local_root(), withByte(0x41, span("node-local"))) == "row");
}

// doc/consensus/state-deltas.md, sections 2 and 14; header-v2.md, M5, 3
TEST_CASE("the write log of a block: the covered databases, nested sessions, a second writer",
          "[storage][psitri][write-log]")
{
   SharedDatabase shared(directory("write-log"), config, psibase::storage::open_mode::create_new);
   auto           writer = shared.createWriter();
   using Log             = Database::WriteLog;
   auto record           = [](DbId id, std::string_view key)
   { return std::pair{id, std::vector<char>(key.begin(), key.end())}; };

   Database db(shared, shared.emptyRevision());
   auto     session = db.startWrite(writer);
   // Nothing is kept until it is asked for
   put(db, DbId::service, "v", "before");
   CHECK(db.takeWritten().empty());

   db.logWrites(true);
   put(db, DbId::service, "v", "a");
   put(db, DbId::native, "v", "b");
   // A database no delta covers is not logged (writeOnly is events0, the
   // history index, each node's own)
   put(db, DbId::writeOnly, "v", "event");
   put(db, DbId::blockLog, "v", "log");
   put(db, DbId::blockProof, "v", "proof");
   // A removal is a record like a put; a row written again has a record
   // for each write
   db.kvRemoveRaw(DbId::service, span("a"));
   {
      // A nested session that is abandoned takes its records with it
      auto nested = db.startWrite(writer);
      put(db, DbId::service, "v", "gone");
      db.kvRemoveRaw(DbId::native, span("b"));
   }
   {
      auto nested = db.startWrite(writer);
      put(db, DbId::native, "v", "kept");
      nested.commit();
   }
   // A second writer's records join the log at its end, in their order
   db.appendWritten(
       Log{record(DbId::events1, "e1"), record(DbId::events3, "e3"), record(DbId::events1, "e1")});
   put(db, DbId::service, "v", "after");
   // A record of a database no delta covers is refused, and none of the
   // records it came with is kept
   REQUIRE_THROWS(db.appendWritten(Log{record(DbId::events2, "e2"), record(DbId::writeOnly, "x")}));
   REQUIRE_THROWS(db.appendWritten(Log{record(DbId::blockLog, "x")}));
   CHECK(db.takeWritten() == Log{record(DbId::service, "a"), record(DbId::native, "b"),
                                 record(DbId::service, "a"), record(DbId::native, "kept"),
                                 record(DbId::events1, "e1"), record(DbId::events3, "e3"),
                                 record(DbId::events1, "e1"), record(DbId::service, "after")});

   // Taken: the log is empty and goes on
   CHECK(db.takeWritten().empty());
   put(db, DbId::service, "v", "next");
   CHECK(db.takeWritten() == Log{record(DbId::service, "next")});
   // The databases of index threads 1 to 3 are covered: what this session
   // writes there itself is logged like a write of `service`
   put(db, DbId::events1, "v", "one");
   put(db, DbId::events3, "v", "three");
   db.kvRemoveRaw(DbId::events1, span("one"));
   put(db, DbId::events2, "v", "two");
   CHECK(db.takeWritten() == Log{record(DbId::events1, "one"), record(DbId::events3, "three"),
                                 record(DbId::events1, "one"), record(DbId::events2, "two")});
   // Records appended in a nested session that is abandoned go with it
   {
      auto nested = db.startWrite(writer);
      db.appendWritten(Log{record(DbId::events2, "e2")});
   }
   CHECK(db.takeWritten().empty());
   {
      auto nested = db.startWrite(writer);
      db.appendWritten(Log{record(DbId::events2, "e2")});
      nested.commit();
   }
   CHECK(db.takeWritten() == Log{record(DbId::events2, "e2")});

   // A session that keeps no log keeps none of another writer's records
   db.logWrites(false);
   db.appendWritten(Log{record(DbId::events1, "e1")});
   put(db, DbId::service, "v", "unlogged");
   CHECK(db.takeWritten().empty());
   // (and still refuses what is no record of a write log)
   REQUIRE_THROWS(db.appendWritten(Log{record(DbId::writeOnly, "x")}));
}

// doc/consensus/state-deltas.md, section 14: the one table of the node's
// databases and their numbers in a delta.
// (rust/node/psinode-native/src/state_delta.rs: number_of, database_of,
// is_covered.)
TEST_CASE("the databases of a delta and their numbers", "[state-delta][databases]")
{
   namespace sd = psibase::state_delta;
   struct Row
   {
      std::uint32_t number;
      DbId          db;
      bool          covered;
   };
   const Row rows[] = {{0, DbId::native, true},     {1, DbId::service, true},
                       {2, DbId::writeOnly, false}, {3, DbId::events1, true},
                       {4, DbId::events2, true},    {5, DbId::events3, true}};
   for (const auto& row : rows)
   {
      INFO("database " << row.number);
      CHECK(sd::numberOf(row.db) == std::optional{row.number});
      CHECK(sd::databaseOf(row.number) == std::optional{row.db});
      CHECK(sd::isCovered(row.db) == row.covered);
   }
   CHECK(sd::dbNative == 0);
   CHECK(sd::dbService == 1);
   CHECK(sd::dbEvents0 == 2);
   CHECK(sd::dbEvents1 == 3);
   CHECK(sd::dbEvents2 == 4);
   CHECK(sd::dbEvents3 == 5);
   CHECK(sd::dbLast == 5);
   // (the numbers services open the index databases by are not these)
   CHECK(static_cast<std::uint32_t>(DbId::events1) == 17);
   CHECK(static_cast<std::uint32_t>(DbId::events3) == 19);
   // The form defines no other number, and no other database of the node
   // is in a delta
   CHECK(!sd::databaseOf(6));
   CHECK(!sd::databaseOf(17));
   for (auto db : {DbId::blockLog, DbId::blockProof, DbId::prevAuthServices, DbId::subjective,
                   DbId::nativeSubjective, DbId::temporary})
   {
      CHECK(!sd::numberOf(db));
      CHECK(!sd::isCovered(db));
   }
}

// doc/consensus/state-deltas.md, section 14, rule 10: a delta is refused
// at its first record of database 2 (events0), whatever the record's
// kind, and what was written before that record is not kept
TEST_CASE("a delta with events0 is refused when it is applied", "[storage][psitri][state-delta]")
{
   namespace sd = psibase::state_delta;
   SharedDatabase shared(directory("delta-events0"), config,
                         psibase::storage::open_mode::create_new);
   auto           writer = shared.createWriter();
   auto           bytes = [](std::string_view text) { return sd::Bytes(text.begin(), text.end()); };
   const std::string refusal =
       "state delta: database 2 (events0) is in the delta and is no part of the chain's state";

   // The state the deltas are applied to: a row in `service`
   ConstRevisionPtr base;
   {
      Database db(shared, shared.emptyRevision());
      auto     session = db.startWrite(writer);
      put(db, DbId::service, "old", "row");
      base = db.getModifiedRevision();
   }
   auto delta = [&](sd::Kind kind, bool serviceFirst)
   {
      sd::Writer out{7, 7};
      // (a record of `service` before it: database 1 comes before 2)
      if (serviceFirst)
         out.put(sd::dbService, bytes("row"), bytes("new"));
      if (kind == sd::Kind::put)
         out.put(sd::dbEvents0, bytes("event"), bytes("value"));
      else if (kind == sd::Kind::remove)
         out.remove(sd::dbEvents0, bytes("event"));
      else
         out.part(sd::dbEvents0, bytes("event"), sd::Bytes{1, 0, 0});
      return out.finish();
   };
   for (auto kind : {sd::Kind::put, sd::Kind::remove, sd::Kind::part})
   {
      for (bool serviceFirst : {false, true})
      {
         INFO("kind " << int(kind) << (serviceFirst ? ", after a record of service" : ""));
         auto file = delta(kind, serviceFirst);
         // Reading takes it: the form defines the number
         {
            sd::Reader  reader{file};
            std::size_t records = 0;
            bool        events0 = false;
            while (auto record = reader.next())
            {
               ++records;
               events0 = events0 || record->database == sd::dbEvents0;
            }
            CHECK(records == (serviceFirst ? 2u : 1u));
            CHECK(events0);
         }
         // Applying refuses it
         {
            Database db(shared, base);
            auto     session = db.startWrite(writer);
            try
            {
               sd::apply(db, file);
               FAIL("the delta was applied");
            }
            catch (sd::Fault& e)
            {
               CHECK(e.what() == refusal);
            }
            // (the record before it was written to the session, which the
            // caller drops: nothing is published)
            if (serviceFirst)
               CHECK(value(db, DbId::service, "row") == "new");
            CHECK(!db.kvGetRaw(DbId::writeOnly, span("event")));
         }
         // The store is as it was
         Database again(shared, base);
         auto     reading = again.startRead();
         CHECK(value(again, DbId::service, "row") == "old");
         CHECK(!again.kvGetRaw(DbId::writeOnly, span("event")));
      }
   }

   // Databases 3 to 5 are the chain's state: their records are written to
   // the databases of index threads 1 to 3, each to its own and to no
   // other. A put, a part and a remove, as for any other database.
   const DbId events[] = {DbId::events1, DbId::events2, DbId::events3};
   for (std::uint32_t number : {sd::dbEvents1, sd::dbEvents2, sd::dbEvents3})
   {
      INFO("database " << number);
      const DbId own = *sd::databaseOf(number);
      CHECK(own == events[number - sd::dbEvents1]);
      ConstRevisionPtr after;
      {
         sd::Writer out{7, 7};
         out.put(number, bytes("event"), bytes("value"));
         out.put(number, bytes("gone"), bytes("soon"));
         auto     file = out.finish();
         Database db(shared, base);
         auto     session = db.startWrite(writer);
         auto     applied = sd::apply(db, file);
         CHECK(applied.records[0] == 2);
         for (DbId id : events)
         {
            INFO("read from " << static_cast<unsigned>(id));
            CHECK(value(db, id, "event") == (id == own ? "value" : "<missing>"));
            CHECK(value(db, id, "gone") == (id == own ? "soon" : "<missing>"));
         }
         CHECK(value(db, DbId::service, "event") == "<missing>");
         CHECK(!db.kvGetRaw(DbId::writeOnly, span("event")));
         after = session.writeRevision(blockId(40 + number));
      }
      {
         // The next block's delta on the stored state: a part of the one
         // row, the other removed
         sd::Writer out{8, 8};
         out.part(number, bytes("event"), sd::Bytes{'v' ^ 'V', 0, 0, 0, 0});
         out.remove(number, bytes("gone"));
         auto     file = out.finish();
         Database db(shared, after);
         auto     session = db.startWrite(writer);
         CHECK(value(db, own, "event") == "value");
         auto applied = sd::apply(db, file);
         CHECK(applied.records[0] + applied.records[1] + applied.records[2] == 2);
         CHECK(value(db, own, "event") == "Value");
         CHECK(value(db, own, "gone") == "<missing>");
      }
      // The state the first delta was applied to has none of it
      Database again(shared, base);
      auto     reading = again.startRead();
      CHECK(value(again, own, "event") == "<missing>");
   }
}

// The same rule over the cases both nodes run: `refusedWhenApplied` of
// doc/consensus/vectors/state-deltas.json (the Rust node:
// a_delta_with_events0_is_refused_when_applied in
// rust/node/psinode-native/tests/state_deltas.rs). Each is refused with
// the rule's words, whatever kind its record of database 2 is and
// whatever else it holds, and the store is as it was. (The part record's
// row is not there: the refusal comes before the row is looked for.)
TEST_CASE("the deltas of the vectors with events0 are refused when they are applied",
          "[storage][psitri][state-delta][vectors]")
{
   namespace sd = psibase::state_delta;
   SharedDatabase    shared(directory("delta-events0-vectors"), config,
                            psibase::storage::open_mode::create_new);
   auto              writer = shared.createWriter();
   const std::string refusal =
       "state delta: database 2 (events0) is in the delta and is no part of the chain's state";

   // The state the deltas are applied to: a row in `service`
   ConstRevisionPtr base;
   {
      Database db(shared, shared.emptyRevision());
      auto     session = db.startWrite(writer);
      put(db, DbId::service, "old", "row");
      base = db.getModifiedRevision();
   }

   std::ifstream in{PSIBASE_STATE_DELTA_VECTORS, std::ios::binary};
   REQUIRE(in.good());
   const std::string   text{std::istreambuf_iterator<char>{in}, {}};
   rapidjson::Document doc;
   doc.Parse(text.data(), text.size());
   REQUIRE(!doc.HasParseError());
   REQUIRE(doc.HasMember("refusedWhenApplied"));
   const auto unhex = [](std::string_view hex)
   {
      const auto digit = [](char c) -> unsigned
      { return c <= '9' ? c - '0' : (c | 0x20) - 'a' + 10; };
      sd::Bytes out;
      for (std::size_t i = 0; i + 1 < hex.size(); i += 2)
         out.push_back(static_cast<unsigned char>(digit(hex[i]) << 4 | digit(hex[i + 1])));
      return out;
   };
   // What the store holds in the databases a delta writes, by reading
   const auto held = [&](const ConstRevisionPtr& revision)
   {
      Database                                               db(shared, revision);
      auto                                                   reading = db.startRead();
      std::vector<std::tuple<int, std::string, std::string>> rows;
      for (auto id : {DbId::native, DbId::service, DbId::writeOnly})
      {
         std::vector<char> key;
         while (auto row = db.kvGreaterEqualRaw(id, key, 0))
         {
            rows.emplace_back(static_cast<int>(id), std::string(row->key.begin(), row->key.end()),
                              std::string(row->value.begin(), row->value.end()));
            key.assign(row->key.begin(), row->key.end());
            key.push_back(0);
         }
      }
      return rows;
   };
   const auto before = held(base);
   REQUIRE(before.size() == 1);
   std::size_t cases = 0;
   for (const auto& v : doc["refusedWhenApplied"].GetArray())
   {
      INFO(v["name"].GetString());
      const auto file = unhex(v["delta"].GetString());
      {
         Database db(shared, base);
         auto     session = db.startWrite(writer);
         try
         {
            sd::apply(db, file);
            FAIL_CHECK("the delta was applied");
         }
         catch (sd::Fault& e)
         {
            CHECK(e.what() == refusal);
         }
         CHECK(!db.kvGetRaw(DbId::writeOnly, span("e")));
         // (the session is dropped, as the caller drops it)
      }
      CHECK(held(base) == before);
      ++cases;
   }
   CHECK(cases >= 4);
   // A case a node applies holds no such record, and is applied
   bool applied = false;
   for (const auto& v : doc["vectors"].GetArray())
   {
      if (std::string_view{v["name"].GetString()} != "put: a row that was not there")
         continue;
      Database   db(shared, base);
      auto       session = db.startWrite(writer);
      const auto result  = sd::apply(db, unhex(v["delta"].GetString()));
      CHECK(result.records[0] == 1);
      CHECK(result.records[1] == 0);
      CHECK(result.records[2] == 0);
      applied = true;
   }
   CHECK(applied);
}

// doc/consensus/state-deltas.md, section 12: a record of `native` in a
// delta is a peer's bytes, and the node reads the row afterwards as one
// it wrote. The row is held to the write check of the table its key names
// (verifyNativeRowOfDelta), and the refusal is that check's own text after
// the table. A record of another database is not looked at.
TEST_CASE("a record of native in a delta is held to the write check of its table",
          "[storage][psitri][state-delta][native-rows]")
{
   namespace sd = psibase::state_delta;
   SharedDatabase shared(directory("delta-native-rows"), config,
                         psibase::storage::open_mode::create_new);
   auto           writer  = shared.createWriter();
   auto           bytesOf = [](const auto& chars) { return sd::Bytes(chars.begin(), chars.end()); };
   auto           keyOf   = [&](const auto& key) { return bytesOf(psio::to_key(key)); };
   auto           packed  = [&](const auto& row) { return bytesOf(psio::to_pssz(row)); };
   auto           chars   = [](const sd::Bytes& v)
   { return std::span<const char>{reinterpret_cast<const char*>(v.data()), v.size()}; };
   auto text = [](unsigned table, std::string_view why)
   { return "state delta: native table " + std::to_string(table) + ": " + std::string(why); };

   // The state the deltas are applied to: the chain's limits, and a row
   // of a table no delta may write (put here as the node itself could)
   const auto      configKey = keyOf(ConfigRow{}.key());
   const sd::Bytes strayKey{0, 9, 0, 1};
   const sd::Bytes stray{1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
   ConstRevisionPtr base;
   {
      Database db(shared, shared.emptyRevision());
      auto     session = db.startWrite(writer);
      db.kvPutRaw(DbId::native, chars(configKey), chars(packed(ConfigRow{})));
      db.kvPutRaw(DbId::native, chars(strayKey), chars(stray));
      base = db.getModifiedRevision();
   }
   // What a delta leaves under `key`, and why it was refused if it was.
   // (Nothing is published: the session is dropped, as a caller drops it.)
   struct After
   {
      std::string              refusal;
      std::optional<sd::Bytes> row;
   };
   auto after = [&](const sd::Bytes& file, const sd::Bytes& key, DbId in = DbId::native)
   {
      Database db(shared, base);
      auto     session = db.startWrite(writer);
      After    result;
      try
      {
         sd::apply(db, file);
      }
      catch (sd::Fault& e)
      {
         result.refusal = e.what();
      }
      if (auto row = db.kvGetRaw(in, chars(key)))
         result.row = sd::Bytes(row->begin(), row->end());
      return result;
   };
   // Two deltas in order: the second is applied to the state the first
   // left (one delta holds one record of a key). The first is taken.
   auto afterBoth = [&](const sd::Bytes& first, const sd::Bytes& second, const sd::Bytes& key)
   {
      Database db(shared, base);
      auto     session = db.startWrite(writer);
      After    result;
      sd::apply(db, first);
      try
      {
         sd::apply(db, second);
      }
      catch (sd::Fault& e)
      {
         result.refusal = e.what();
      }
      if (auto row = db.kvGetRaw(DbId::native, chars(key)))
         result.row = sd::Bytes(row->begin(), row->end());
      return result;
   };
   auto putOf = [](std::uint32_t database, const sd::Bytes& key, const sd::Bytes& value)
   {
      sd::Writer out{7, 7};
      out.put(database, key, value);
      return out.finish();
   };
   auto removeOf = [](std::uint32_t database, const sd::Bytes& key)
   {
      sd::Writer out{7, 7};
      out.remove(database, key);
      return out.finish();
   };

   // A row of every table a delta may write. The code is a stream of
   // bytes that are no module: it is held to the rule for stored code, and
   // neither admitted nor compiled when a delta brings it.
   const std::vector<std::uint8_t> code{'n', 'o', ' ', 'm', 'o', 'd', 'u', 'l', 'e'};
   const CodeByHashRow             codeByHash = codeRowOfModule(code, 0, 0);
   const CodeRow        codeRow{.codeNum = AccountNumber{"alice"}, .codeHash = codeByHash.codeHash};
   const ScheduledSnapshotRow snapshot{.blockNum = 9};
   const DeltaCommitRow       commit{.producer = AccountNumber{"prod"},
                                     .through  = 7,
                                     .commit   = sha256(code.data(), 2)};
   DeltaAttestRow attest;
   attest.changes = {ProducerChangeBlocks{3, 4}};
   // (the further code entries of an account: one entry, of the kind 1)
   const CodeEntriesRow codeEntries{
       .account = AccountNumber{"alice"},
       .entries = {CodeEntry{.kind = 1, .hash = codeByHash.codeHash}}};
   struct Row
   {
      unsigned    table;
      std::string name;
      sd::Bytes   key;
      sd::Bytes   value;
      // Why the row with a byte after it, and bytes of its length that
      // are all ones, are refused, where that is not for their form
      std::string longer = {};
      std::string filled = {};
   };
   const std::vector<Row> rows = {
       {1, "StatusRow", keyOf(statusKey()), packed(StatusRow{})},
       {2, "CodeRow", keyOf(codeRow.key()), packed(codeRow)},
       // (the code is the row's last member and ends where the row ends:
       // a byte after the row is one more byte of code, of another hash)
       {3, "CodeByHashRow", keyOf(codeByHash.key()), packed(codeByHash),
        "CodeByHashRow has incorrect codeHash"},
       {5, "WasmConfigRow", keyOf(WasmConfigRow{}.key(transactionWasmConfigTable)),
        packed(WasmConfigRow{})},
       {6, "WasmConfigRow", keyOf(WasmConfigRow{}.key(proofWasmConfigTable)),
        packed(WasmConfigRow{})},
       {7, "ConfigRow", configKey, packed(ConfigRow{})},
       {12, "ScheduledSnapshotRow", keyOf(snapshot.key()), packed(snapshot)},
       // (the settings of index requests: 16 bytes, every member a number.
       // Bytes that are all ones are a row whose limit for a block is
       // more than a block may hold)
       {24, "IndexConfigRow", keyOf(IndexConfigRow{}.key()), packed(IndexConfigRow{}), {},
        "maxCannotFailEventsPerBlock is more than the index requests a block may hold"},
       // (a row of one length, every member a number: any bytes of that
       // length are a row, of another checkpoint and producer)
       {25, "DeltaCommitRow", keyOf(commit.key()), packed(commit), {},
        "DeltaCommitRow has incorrect key"},
       {26, "DeltaAttestRow", keyOf(deltaAttestKey()), packed(attest)},
       // (a row of 54 bytes: cut short, with a byte after it and filled
       // with ones it is no packed row)
       {34, "CodeEntriesRow", keyOf(codeEntries.key()), packed(codeEntries)},
   };
   for (const auto& row : rows)
   {
      INFO("table " << row.table);
      REQUIRE(row.key.size() > 2);
      CHECK(static_cast<unsigned>((row.key[0] << 8) | row.key[1]) == row.table);
      // The row is taken
      {
         const auto got = after(putOf(sd::dbNative, row.key, row.value), row.key);
         CHECK(got.refusal == "");
         CHECK(got.row == std::optional{row.value});
      }
      // Bytes that are not exactly its packing are not: the row cut
      // short, no bytes, bytes that are no row, and the row with a byte
      // after it
      const std::string form = row.name + " has invalid format";
      auto              cut  = row.value;
      cut.resize(row.value.size() / 2);
      auto longer = row.value;
      longer.push_back(0);
      const std::pair<sd::Bytes, std::string> wrong[] = {
          {cut, form},
          {sd::Bytes{}, form},
          {sd::Bytes(row.value.size(), 0xFF), row.filled.empty() ? form : row.filled},
          {longer, row.longer.empty() ? form : row.longer}};
      for (const auto& [value, why] : wrong)
      {
         INFO("a value of " << value.size() << " bytes for one of " << row.value.size());
         const auto got = after(putOf(sd::dbNative, row.key, value), row.key);
         CHECK(got.refusal == text(row.table, why));
         // (the row there, if any, is as it was)
         CHECK(got.row == (row.table == 7 ? std::optional{row.value} : std::nullopt));
      }
      // The row under another key of its table is not
      {
         auto key = row.key;
         key.push_back(0);
         const auto got = after(putOf(sd::dbNative, key, row.value), key);
         CHECK(got.refusal == text(row.table, row.name + " has incorrect key"));
         CHECK(!got.row);
      }
      // Its removal is taken
      {
         const auto got = after(removeOf(sd::dbNative, row.key), row.key);
         CHECK(got.refusal == "");
         CHECK(!got.row);
      }
      // The same records in `service` are a service's rows, whatever
      // their bytes
      {
         const auto got = after(putOf(sd::dbService, row.key, cut), row.key, DbId::service);
         CHECK(got.refusal == "");
         CHECK(got.row == std::optional{cut});
      }
   }

   // The record of recent blocks (table 30,
   // doc/consensus/claims-build.md, 2.2): a row is taken when it unpacks,
   // its key is its slot's and the number its id begins with is one that
   // writes that slot. It is never removed.
   {
      auto rowOf = [](std::uint8_t slot, std::uint32_t num)
      {
         RecentBlockRow row{.slot = slot};
         row.blockId.fill(0xab);
         for (int i = 0; i < 4; ++i)
            row.blockId[i] = static_cast<std::uint8_t>(num >> (24 - 8 * i));
         return row;
      };
      const std::string notItsSlot = "RecentBlockRow's block does not write its slot";
      struct Case
      {
         std::uint8_t  slot;
         std::uint32_t num;
         std::string   refusal;
      };
      const Case cases[] = {
          // (the low 7 bits of the number)
          {5, 133, ""},
          {5, 5, ""},
          {127, 255, ""},
          {0, 128, ""},
          {6, 133, notItsSlot},
          {5, 134, notItsSlot},
          // (the number's high bits do not name a slot of old blocks)
          {0x85, 133, notItsSlot},
          // (the chain's first block: its own slot, and slot 128)
          {2, 2, ""},
          {0x80, 2, ""},
          {0x82, 2, notItsSlot},
          // (a multiple of 8,192: slot 0, and the old slot of its
          // quotient; no other number writes an old slot)
          {0, 8192, ""},
          {0x81, 8192, ""},
          {0x80, 8192, notItsSlot},
          {0x81, 8193, notItsSlot},
          {0x83, 3 * 8192, ""},
          {0x80, 128 * 8192, ""},
          {0x81, 129 * 8192, ""},
          // (no block has the number 0 or 1)
          {0, 0, notItsSlot},
          {0x80, 0, notItsSlot},
          {1, 1, notItsSlot},
      };
      for (const auto& item : cases)
      {
         INFO("slot " << unsigned{item.slot} << ", block " << item.num);
         const auto row = rowOf(item.slot, item.num);
         const auto key = keyOf(recentBlockKey(item.slot));
         // (the key: the table, index 0, the slot; the row: 33 bytes)
         CHECK(key == sd::Bytes{0, 30, 0, item.slot});
         CHECK(packed(row).size() == 33);
         const auto got = after(putOf(sd::dbNative, key, packed(row)), key);
         CHECK(got.refusal == (item.refusal.empty() ? "" : text(30, item.refusal)));
         CHECK(got.row == (item.refusal.empty() ? std::optional{packed(row)} : std::nullopt));
      }
      const auto row = rowOf(5, 133);
      const auto key = keyOf(recentBlockKey(5));
      // Bytes that are not exactly its packing
      auto cut = packed(row);
      cut.pop_back();
      auto longer = packed(row);
      longer.push_back(0);
      for (const auto& value : {cut, longer, sd::Bytes{}})
      {
         const auto got = after(putOf(sd::dbNative, key, value), key);
         CHECK(got.refusal == text(30, "RecentBlockRow has invalid format"));
         CHECK(!got.row);
      }
      // The row under another slot's key, and under a longer key
      for (const auto& other : {keyOf(recentBlockKey(6)), sd::Bytes{0, 30, 0, 5, 0}})
      {
         const auto got = after(putOf(sd::dbNative, other, packed(row)), other);
         CHECK(got.refusal == text(30, "RecentBlockRow has incorrect key"));
         CHECK(!got.row);
      }
      // Its removal is refused, of a row that is there and of one that is
      // not: the row stays
      {
         // (there: an earlier delta put it)
         const auto got = afterBoth(putOf(sd::dbNative, key, packed(row)),
                                    removeOf(sd::dbNative, key), key);
         CHECK(got.refusal == text(30, "Unrecognized key in nativeConstrained"));
         CHECK(got.row == std::optional{packed(row)});
      }
      {
         const auto got = after(removeOf(sd::dbNative, key), key);
         CHECK(got.refusal == text(30, "Unrecognized key in nativeConstrained"));
      }
   }

   // The deployment tree (table 33, doc/consensus/deployment-directory.md,
   // 7.2): the node alone writes its rows in a block, and a delta carries
   // them. A row is taken when its key and its bytes are a row of the
   // tree, and its removal is taken at a key of the tree, of a row that
   // is there and of one that is not (a leaf goes, a fork is taken out).
   // (Every form of a row: DeploymentTreeTests.)
   {
      const sd::Bytes root{0, 33, 0};
      // (the root row: one link, here of no bit of an account)
      sd::Bytes link(9, 0);
      link.insert(link.end(), 32, 7);
      {
         const auto got = after(putOf(sd::dbNative, root, link), root);
         CHECK(got.refusal == "");
         CHECK(got.row == std::optional{link});
      }
      auto cut = link;
      cut.pop_back();
      auto longer = link;
      longer.push_back(0);
      for (const auto& value : {cut, longer, sd::Bytes{}})
      {
         const auto got = after(putOf(sd::dbNative, root, value), root);
         CHECK(got.refusal == text(33, "invalid deployment link length"));
         CHECK(!got.row);
      }
      {
         // (more bits of an account than an account has)
         auto bits      = link;
         bits[8]        = 65;
         const auto got = after(putOf(sd::dbNative, root, bits), root);
         CHECK(got.refusal == text(33, "invalid deployment prefix"));
         CHECK(!got.row);
      }
      // A key of the table that is no key of the tree: put and removed
      const sd::Bytes other{0, 33, 2};
      {
         const auto got = after(putOf(sd::dbNative, other, link), other);
         CHECK(got.refusal == text(33, "invalid deployment key"));
         CHECK(!got.row);
      }
      {
         const auto got = after(removeOf(sd::dbNative, other), other);
         CHECK(got.refusal == text(33, "invalid deployment key"));
      }
      // The removal of the root row
      {
         const auto got =
             afterBoth(putOf(sd::dbNative, root, link), removeOf(sd::dbNative, root), root);
         CHECK(got.refusal == "");
         CHECK(!got.row);
      }
      {
         const auto got = after(removeOf(sd::dbNative, root), root);
         CHECK(got.refusal == "");
      }
   }

   // What a table's write check says besides the form and the key
   {
      // (the code is not the code of its hash)
      auto wrong = codeByHash;
      wrong.code.push_back('!');
      const auto key = keyOf(wrong.key());
      const auto got = after(putOf(sd::dbNative, key, packed(wrong)), key);
      CHECK(got.refusal == text(3, "CodeByHashRow has incorrect codeHash"));
      CHECK(!got.row);
   }
   {
      // (a code row under the key of another service)
      const auto key = keyOf(codeKey(AccountNumber{"bob"}));
      const auto got = after(putOf(sd::dbNative, key, packed(codeRow)), key);
      CHECK(got.refusal == text(2, "CodeRow has incorrect key"));
   }
   {
      ConfigRow limits;
      limits.maxKeySize = 129;
      const auto got    = after(putOf(sd::dbNative, configKey, packed(limits)), configKey);
      CHECK(got.refusal == text(7, "maxKeySize too big for the storage engine"));
      CHECK(got.row == std::optional{packed(ConfigRow{})});
   }
   {
      // (the settings of index requests: a root service named, the most a
      // block may hold, and one more)
      const auto key = keyOf(IndexConfigRow{}.key());
      CHECK(key == sd::Bytes{0, 24, 0});
      IndexConfigRow row;
      row.eventRootService            = AccountNumber{"merkle"};
      row.maxCannotFailEventsPerBlock = maxBlockIndexEvents;
      {
         const auto got = after(putOf(sd::dbNative, key, packed(row)), key);
         CHECK(got.refusal == "");
         CHECK(got.row == std::optional{packed(row)});
      }
      row.maxCannotFailEventsPerBlock = maxBlockIndexEvents + 1;
      const auto got                  = after(putOf(sd::dbNative, key, packed(row)), key);
      CHECK(
          got.refusal ==
          text(24, "maxCannotFailEventsPerBlock is more than the index requests a block may hold"));
      CHECK(!got.row);
   }
   for (auto table : {transactionWasmConfigTable, proofWasmConfigTable})
   {
      WasmConfigRow none;
      none.numExecutionMemories = 0;
      WasmConfigRow many;
      many.numExecutionMemories = WasmConfigRow::maxExecutionMemories + 1;
      const auto key            = keyOf(none.key(table));
      CHECK(after(putOf(sd::dbNative, key, packed(none)), key).refusal ==
            text(table, "numExecutionMemories too small for a service to run"));
      CHECK(after(putOf(sd::dbNative, key, packed(many)), key).refusal ==
            text(table, "numExecutionMemories too big"));
   }
   {
      // (the limits for proofs have ceilings of their own, 512 pages and
      // a table of 8,192 elements, which the limits for transactions
      // may pass: doc/consensus/claims-build.md, 4.1)
      WasmConfigRow pages;
      pages.vmOptions.max_pages = 513;
      WasmConfigRow elements;
      elements.vmOptions.max_table_elements = 8193;
      const auto ofProofs                   = keyOf(pages.key(proofWasmConfigTable));
      const auto ofTransactions             = keyOf(pages.key(transactionWasmConfigTable));
      CHECK(after(putOf(sd::dbNative, ofProofs, packed(pages)), ofProofs).refusal ==
            text(proofWasmConfigTable,
                 "wasm configuration for proofs: max_pages is 513, above its ceiling of 512"));
      CHECK(after(putOf(sd::dbNative, ofProofs, packed(elements)), ofProofs).refusal ==
            text(proofWasmConfigTable,
                 "wasm configuration for proofs: max_table_elements is "
                 "8193, above its ceiling of 8192"));
      CHECK(after(putOf(sd::dbNative, ofTransactions, packed(pages)), ofTransactions).refusal ==
            "");
      CHECK(after(putOf(sd::dbNative, ofTransactions, packed(elements)), ofTransactions).refusal ==
            "");
   }

   // The table of notifications: a put in a block gets no check, and a
   // delta's record gets none
   {
      const auto key = keyOf(notifyKey(NotifyType::acceptTransaction));
      CHECK(key[1] == 8);
      for (const auto& value : {sd::Bytes{}, sd::Bytes{1, 2, 3}, sd::Bytes(100, 0xFF)})
      {
         const auto got = after(putOf(sd::dbNative, key, value), key);
         CHECK(got.refusal == "");
         CHECK(got.row == std::optional{value});
      }
      CHECK(after(removeOf(sd::dbNative, key), key).refusal == "");
   }

   // Every other table is refused, a put and a removal alike: the tables
   // of the node's other databases, a number that was a table once (4),
   // and numbers that are no table
   for (unsigned table : {0u, 4u, 9u, 10u, 11u, 13u, 14u, 15u, 19u, 23u, 27u, 255u, 256u, 65535u})
   {
      INFO("table " << table);
      const sd::Bytes key{static_cast<unsigned char>(table >> 8),
                          static_cast<unsigned char>(table), 0};
      const auto put = after(putOf(sd::dbNative, key, packed(StatusRow{})), key);
      CHECK(put.refusal == text(table, "Unrecognized key in nativeConstrained"));
      CHECK(!put.row);
      CHECK(after(removeOf(sd::dbNative, key), key).refusal ==
            text(table, "Unrecognized key in nativeConstrained"));
      // (the two bytes alone are a key of the table)
      const sd::Bytes prefix{key[0], key[1]};
      CHECK(after(putOf(sd::dbNative, prefix, {}), prefix).refusal ==
            text(table, "Unrecognized key in nativeConstrained"));
   }
   // (a removal does not need the row to be there to be refused, and a
   // row that is there stays)
   {
      const auto got = after(removeOf(sd::dbNative, strayKey), strayKey);
      CHECK(got.refusal == text(9, "Unrecognized key in nativeConstrained"));
      CHECK(got.row == std::optional{stray});
   }
   // A key too short to name a table
   for (const auto& key : {sd::Bytes{}, sd::Bytes{1}, sd::Bytes{0}})
   {
      INFO("a key of " << key.size() << " bytes");
      const std::string refusal =
          "state delta: native table none: Unrecognized key in nativeConstrained";
      const auto        put     = after(putOf(sd::dbNative, key, packed(StatusRow{})), key);
      CHECK(put.refusal == refusal);
      CHECK(!put.row);
      CHECK(after(removeOf(sd::dbNative, key), key).refusal == refusal);
   }

   // A part record is held to the row it leaves
   {
      auto part = [&](const sd::Bytes& key, const sd::Bytes& before, const sd::Bytes& value)
      {
         const sd::Change change{
             .database = sd::dbNative, .key = key, .before = before, .after = value};
         auto       file = sd::blockDelta(7, std::span{&change, 1});
         sd::Reader reader{file};
         auto       record = reader.next();
         REQUIRE(record);
         REQUIRE(record->kind == sd::Kind::part);
         return file;
      };
      const auto was = packed(ConfigRow{});
      ConfigRow  smaller;
      smaller.maxKeySize = 64;
      ConfigRow larger;
      larger.maxKeySize = 129;
      REQUIRE(packed(smaller).size() == was.size());
      {
         const auto got = after(part(configKey, was, packed(smaller)), configKey);
         CHECK(got.refusal == "");
         CHECK(got.row == std::optional{packed(smaller)});
      }
      {
         const auto got = after(part(configKey, was, packed(larger)), configKey);
         CHECK(got.refusal == text(7, "maxKeySize too big for the storage engine"));
         CHECK(got.row == std::optional{was});
      }
      {
         // (bytes that are no row at all: every byte of the last half set)
         auto broken = was;
         for (std::size_t i = was.size() / 2; i < was.size(); ++i)
            broken[i] = 0xFF;
         const auto got = after(part(configKey, was, broken), configKey);
         CHECK(got.refusal != "");
         CHECK(got.refusal.starts_with("state delta: native table 7: "));
         CHECK(got.row == std::optional{was});
      }
      {
         // (of a row of a table no delta may write)
         auto changed = stray;
         changed[3] ^= 1;
         const auto got = after(part(strayKey, stray, changed), strayKey);
         CHECK(got.refusal == text(9, "Unrecognized key in nativeConstrained"));
         CHECK(got.row == std::optional{stray});
      }
   }

   // An account's row of code entries (native table 34,
   // gofractally/psibase#3374) in a delta a joiner applies is held to the
   // canonical form a put in a block is held to, by the same one check
   // (codeEntriesRowRefusal): no block could have left another row. That
   // is so of a put record and of what a part record makes of the row
   // that is there. A removal is taken: an account whose last entry was
   // removed has no row. The rows and the words are those of
   // doc/consensus/vectors/code-entries.json. (The Rust node:
   // a_code_entries_row_in_a_delta_is_held_to_its_canonical_form in
   // rust/node/psinode-native/tests/state_deltas.rs.)
   {
      std::ifstream vectors{PSIBASE_CODE_ENTRIES_VECTORS, std::ios::binary};
      REQUIRE(vectors.good());
      const std::string   json{std::istreambuf_iterator<char>{vectors}, {}};
      rapidjson::Document file;
      file.Parse(json.data(), json.size());
      REQUIRE(!file.HasParseError());
      REQUIRE(file.HasMember("rows"));
      const std::string prefix = file["put"]["deltaPrefix"].GetString();
      CHECK(prefix == "state delta: native table 34: ");
      const auto refused = [&](const char* rule)
      { return prefix + file["refusals"][rule].GetString(); };
      // (lower-case hex)
      const auto unhex = [](const rapidjson::Value& v)
      {
         REQUIRE(v.IsString());
         const auto digit = [](char c) -> unsigned { return c <= '9' ? c - '0' : c - 'a' + 10; };
         const std::string_view hex{v.GetString(), v.GetStringLength()};
         sd::Bytes              out;
         for (std::size_t i = 0; i + 1 < hex.size(); i += 2)
            out.push_back(static_cast<unsigned char>(digit(hex[i]) << 4 | digit(hex[i + 1])));
         return out;
      };

      // THE VECTOR FILE, row by row, each as a put record where its key
      // has no row. The table is the key's first two bytes: every key of
      // table 34 is held to this check, whatever follows them. (A key
      // that is not of table 34 is another table's row, or none: not
      // this check's.)
      std::size_t           taken = 0, notTaken = 0;
      std::set<std::string> words;
      for (const auto& c : file["rows"].GetArray())
      {
         INFO(c["name"].GetString());
         const auto key   = unhex(c["key"]);
         const auto value = unhex(c["value"]);
         if (key.size() < 2 || key[0] != 0 || key[1] != 34)
            continue;
         const auto        got     = after(putOf(sd::dbNative, key, value), key);
         const std::string outcome = c["outcome"].GetString();
         if (outcome == "accepted")
         {
            CHECK(got.refusal == "");
            CHECK(got.row == std::optional{value});
            ++taken;
         }
         else
         {
            REQUIRE(outcome == "refused");
            const std::string why = c["why"].GetString();
            CHECK(got.refusal == prefix + why);
            CHECK(!got.row);
            words.insert(why);
            ++notTaken;
         }
      }
      // (a case for each rule; 9 rows taken and 43 refused when this was
      // written)
      CHECK(words.size() == 7);
      CHECK(taken >= 9);
      CHECK(notTaken >= 43);

      // The part record that makes `value` of `before`: their
      // exclusive-or
      const auto partOf = [](const sd::Bytes& key, const sd::Bytes& before, const sd::Bytes& value)
      {
         REQUIRE(before.size() == value.size());
         sd::Bytes x(value.size());
         for (std::size_t i = 0; i < x.size(); ++i)
            x[i] = before[i] ^ value[i];
         sd::Writer out{7, 7};
         out.part(sd::dbNative, key, x);
         return out.finish();
      };
      // The row of alice with these entries, packed: each a kind and the
      // byte its hash is 32 of
      const auto entriesOf =
          [&](std::initializer_list<std::pair<std::uint8_t, std::uint8_t>> entries)
      {
         CodeEntriesRow row{.account = AccountNumber{"alice"}};
         for (const auto& [kind, byte] : entries)
         {
            CodeEntry entry{.kind = kind};
            entry.hash.fill(byte);
            row.entries.push_back(entry);
         }
         return packed(row);
      };
      const auto key    = keyOf(codeEntriesKey(AccountNumber{"alice"}));
      const auto first  = entriesOf({{1, 0xab}, {7, 0xcd}});
      const auto second = entriesOf({{1, 0xab}, {7, 0xef}});
      const auto third  = entriesOf({{1, 0xab}, {9, 0xef}});
      CHECK(key == sd::Bytes{0, 34, 0, 0x09, 0x17, 0x8f, 0, 0, 0, 0, 0});
      // A part record changes the row that is there: another hash under
      // a kind, and another kind (still rising)
      {
         const auto got =
             afterBoth(putOf(sd::dbNative, key, first), partOf(key, first, second), key);
         CHECK(got.refusal == "");
         CHECK(got.row == std::optional{second});
      }
      {
         const auto got =
             afterBoth(putOf(sd::dbNative, key, second), partOf(key, second, third), key);
         CHECK(got.refusal == "");
         CHECK(got.row == std::optional{third});
      }
      // What a part record would make of it is held to the same form:
      // one that leaves a row no block could have left is refused in the
      // rule's words, and the row stays as it was. (The last two: the
      // account's bytes changed, so the row is another account's under
      // this key; the size of an entry's fixed part changed, so the
      // bytes are no row at all.)
      auto others = third;
      others[4] ^= 1;
      auto wrongSize = third;
      wrongSize[24] ^= 1;
      const std::pair<sd::Bytes, std::string> left[] = {
          {entriesOf({{0, 0xab}, {9, 0xef}}), refused("kindZero")},
          {entriesOf({{1, 0xab}, {9, 0}}), refused("zeroHash")},
          {entriesOf({{1, 0xab}, {1, 0xef}}), refused("kindsNotRising")},
          {entriesOf({{9, 0xab}, {1, 0xef}}), refused("kindsNotRising")},
          {others, refused("key")},
          {wrongSize, refused("format")},
      };
      for (const auto& [value, why] : left)
      {
         INFO(why);
         const auto got =
             afterBoth(putOf(sd::dbNative, key, third), partOf(key, third, value), key);
         CHECK(got.refusal == why);
         CHECK(got.row == std::optional{third});
      }
      // A put record over the row that breaks a rule is refused, and the
      // row stays as it was
      {
         const auto got = afterBoth(putOf(sd::dbNative, key, third),
                                    putOf(sd::dbNative, key, entriesOf({})), key);
         CHECK(got.refusal == refused("noEntry"));
         CHECK(got.row == std::optional{third});
      }
      // The removal of the row that is there: it is gone
      {
         const auto got =
             afterBoth(putOf(sd::dbNative, key, third), removeOf(sd::dbNative, key), key);
         CHECK(got.refusal == "");
         CHECK(!got.row);
      }
   }

   // Nothing of any of it is in the store
   {
      Database db(shared, base);
      auto     reading = db.startRead();
      for (const auto& row : rows)
         if (row.table != 7)
            CHECK(!db.kvGetRaw(DbId::native, chars(row.key)));
      auto kept = db.kvGetRaw(DbId::native, chars(configKey));
      REQUIRE(kept);
      CHECK(sd::Bytes(kept->begin(), kept->end()) == packed(ConfigRow{}));
   }
}

// doc/consensus/state-deltas.md, section 12, the mark of a join that did
// not finish: a database that holds one is opened by the join alone.
// Everything else that opens a database, and the check of the files of
// the deltas, is refused with one text. The twin of
// a_database_with_an_unfinished_join_is_opened_only_by_the_join in
// rust/node/psinode-native/tests/state_deltas.rs.
TEST_CASE("a database with an unfinished join is opened only by the join",
          "[storage][psitri][state-delta][join-mark]")
{
   namespace sd = psibase::state_delta;
   using psibase::storage::open_mode;
   const auto database = directory("join-mark");
   {
      SharedDatabase made(database, config, open_mode::create_new);
      // (the mark is at the database's directory, not the store's)
      CHECK(made.root() == database);
      CHECK(made.directory() == database / "state");
   }
   auto textOf = [](const std::filesystem::path& path)
   {
      std::ifstream in{path, std::ios::binary};
      REQUIRE(in.good());
      return std::string{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
   };
   Checksum256 trusted;
   trusted.fill(0xAB);
   sd::markJoin(database, trusted);
   const auto mark = database / "join-unfinished";
   CHECK(sd::joinMark(database) == mark);
   CHECK(sd::joinIsUnfinished(database));
   std::string line;
   for (int i = 0; i < 32; ++i)
      line += "AB";
   CHECK(textOf(mark) == line + "\n");
   const std::string text =
       "this database holds a join by deltas that did not finish: start with --delta-sync-from "
       "to continue it";
   CHECK(std::string(sd::joinUnfinished) == text);
   for (auto mode : {open_mode::read_only, open_mode::read_write, open_mode::resize,
                     open_mode::create})
   {
      INFO("mode " << static_cast<int>(mode));
      try
      {
         SharedDatabase opened(database, config, mode);
         FAIL("a database with an unfinished join was opened");
      }
      catch (std::exception& e)
      {
         CHECK(e.what() == text);
      }
   }
   const auto deltas = sd::deltasDirectory(database / "state");
   try
   {
      sd::prune::check(deltas);
      FAIL("the files of a database with an unfinished join were checked");
   }
   catch (sd::Fault& e)
   {
      CHECK(e.what() == text);
   }
   // The join opens it
   {
      SharedDatabase joining(database, config, open_mode::resize, SharedDatabase::ToJoin{});
      CHECK(joining.root() == database);
   }
   // With no trusted head the line is `-`; putting the mark again is no
   // error, and neither is removing one that is not there
   sd::markJoin(database, std::nullopt);
   CHECK(textOf(mark) == "-\n");
   sd::unmarkJoin(database);
   sd::unmarkJoin(database);
   CHECK(!sd::joinIsUnfinished(database));
   CHECK(!std::filesystem::exists(mark));
   {
      SharedDatabase opened(database, config, open_mode::resize);
   }
   CHECK_NOTHROW(sd::prune::check(deltas));
   // A temporary database is made new below the directory it is given: a
   // mark there is not its own
   {
      const auto above = directory("join-mark-above");
      std::filesystem::create_directories(above);
      sd::markJoin(above, std::nullopt);
      SharedDatabase temporary(above, config, open_mode::temporary);
      CHECK(temporary.root() == temporary.directory());
      CHECK(temporary.root() != above);
      CHECK(!sd::joinIsUnfinished(temporary.root()));
   }
}

TEST_CASE("psitri persistent subjective survives while session databases reset",
          "[storage][psitri]")
{
   auto path = directory("subjective");
   {
      SharedDatabase     shared(path, config, psibase::storage::open_mode::create_new);
      auto               writer = shared.createWriter();
      Sockets            sockets(shared);
      SocketAutoCloseSet closing;
      Database           db(shared, shared.emptyRevision());
      auto               session = db.startWrite(writer);
      db.checkoutSubjective();
      for (unsigned i = unsigned(DbId::beginIndependent); i < unsigned(DbId::endIndependent); ++i)
         put(db, DbId(i), "committed");
      {
         db.checkoutSubjective();
         put(db, DbId::subjective, "must-abort");
         db.abortSubjective();
      }
      REQUIRE(value(db, DbId::subjective) == "committed");
      REQUIRE(db.commitSubjective(sockets, closing));
   }
   {
      SharedDatabase shared(path, config, psibase::storage::open_mode::read_only);
      Database       db(shared, shared.getHead());
      auto           session = db.startRead();
      db.checkoutSubjective();
      REQUIRE(value(db, DbId::subjective) == "committed");
      REQUIRE(value(db, DbId::nativeSubjective) == "committed");
      REQUIRE(value(db, DbId::session) == "<missing>");
      REQUIRE(value(db, DbId::nativeSession) == "<missing>");
      db.abortSubjective();
   }
}

TEST_CASE("psitri clones isolate metadata, head, subjective and writer ownership",
          "[storage][psitri]")
{
   SharedDatabase shared(directory("clone"), config, psibase::storage::open_mode::create_new);
   auto           writer = shared.createWriter();
   auto           parent = revision(shared, writer, blockId(1), {}, "parent");
   shared.setHead(*writer, parent);
   shared.kvPutSubjective(*writer, DbId::subjective, span("key"), span("parent"));
   auto clone = shared.clone();
   auto cw    = clone.createWriter();
   auto fork  = revision(clone, cw, blockId(2), blockId(1), "clone");
   clone.setHead(*cw, fork);
   clone.kvPutSubjective(*cw, DbId::subjective, span("key"), span("clone"));
   REQUIRE_FALSE(shared.getRevision(*writer, blockId(2)));
   auto parentValue = shared.kvGetSubjective(*writer, DbId::subjective, span("key"));
   REQUIRE(parentValue);
   REQUIRE(std::string(parentValue->begin(), parentValue->end()) == "parent");
   REQUIRE_THROWS(clone.setHead(*writer, parent));
   Database invalid(clone, clone.getHead());
   REQUIRE_THROWS(invalid.startWrite(writer));
   auto next = revision(shared, writer, blockId(3), blockId(1), "new-parent");
   shared.setHead(*writer, next);
   Database cloneRead(clone, clone.getHead());
   auto     read = cloneRead.startRead();
   REQUIRE(value(cloneRead, DbId::service) == "clone");
}

// What names a block's state delta is a part of the block's entry in the
// fork database (doc/consensus/state-deltas.md, section 6): key
// `01 <block id> 21`, the id then the size as a little-endian u64. It is
// written with the entry, is there after the store is opened again, and goes
// when the entry goes.
TEST_CASE("a block's entry holds the reference of its state delta", "[storage][psitri][layout]")
{
   namespace layout = psibase::storage::layout;
   auto       path  = directory("delta-reference");
   const auto first = blockId(1), second = blockId(2), third = blockId(3);
   auto       idBytes = [](const Checksum256& id)
   {
      layout::BlockIdBytes result;
      std::memcpy(result.data(), id.data(), result.size());
      return result;
   };
   StateDeltaRef refOfFirst{}, refOfThird{};
   for (std::size_t i = 0; i < refOfFirst.id.size(); ++i)
   {
      refOfFirst.id[i] = static_cast<unsigned char>(7 * i + 1);
      refOfThird.id[i] = static_cast<unsigned char>(0xf0 - i);
   }
   refOfFirst.size = 295;
   refOfThird.size = 0x0102030405060708ull;
   auto write = [&](SharedDatabase& shared, WriterPtr writer, const Checksum256& id,
                    const Checksum256& previous, std::string_view v,
                    const std::optional<StateDeltaRef>& ref)
   {
      Database db(shared, shared.emptyRevision());
      auto     session = db.startWrite(writer);
      put(db, DbId::service, v);
      StatusRow status{};
      status.head                  = BlockInfo{};
      status.head->header.previous = previous;
      db.kvPut(StatusRow::db, statusKey(), status);
      return session.writeRevision(id, ref);
   };
   auto part = [&](const Checksum256& id, layout::BlockPart p)
   {
      auto k = layout::blockPartKey(idBytes(id), p);
      return std::string(k.begin(), k.end());
   };
   auto keysOf = [](psibase::storage::database& raw)
   {
      auto                     s   = raw.start_write_session();
      auto                     top = s->get_top_root();
      std::vector<std::string> keys;
      std::vector<char>        key;
      while (s->get_greater_equal(top, key, 0, &key, nullptr))
      {
         keys.emplace_back(key.begin(), key.end());
         key.push_back(0);
      }
      return keys;
   };
   using layout::BlockPart;
   {
      SharedDatabase shared(path, config, psibase::storage::open_mode::create_new);
      auto           writer = shared.createWriter();
      // nothing is there before the entry
      CHECK(!shared.getDeltaRef(*writer, first));
      write(shared, writer, first, blockId(0), "one", refOfFirst);
      // (written with the entry: the head has not moved)
      CHECK(shared.getDeltaRef(*writer, first) == refOfFirst);
      // an entry without one: a block of a node that makes no deltas
      write(shared, writer, second, first, "two", std::nullopt);
      auto three = write(shared, writer, third, second, "three", refOfThird);
      shared.setHead(*writer, three);
      CHECK(shared.getDeltaRef(*writer, first) == refOfFirst);
      CHECK(!shared.getDeltaRef(*writer, second));
      CHECK(shared.getDeltaRef(*writer, third) == refOfThird);
      CHECK(!shared.getDeltaRef(*writer, blockId(4)));
      // the states are what they were
      CHECK(shared.getRevision(*writer, first));
      CHECK(shared.getRevision(*writer, second));
      Database head(shared, shared.getHead());
      auto     reading = head.startRead();
      CHECK(value(head, DbId::service) == "three");
   }
   // On disk: the part is after the block's trees, and its value is the 40
   // bytes
   {
      psibase::storage::database raw(path / "state", config,
                                     psibase::storage::open_mode::read_write);
      CHECK(keysOf(raw) == std::vector<std::string>{
                               std::string(1, '\0'),
                               part(first, BlockPart::light),
                               part(first, BlockPart::objective),
                               part(first, layout::eventIndex(0)),
                               part(first, BlockPart::deltaRef),
                               part(second, BlockPart::light),
                               part(second, BlockPart::objective),
                               part(second, layout::eventIndex(0)),
                               part(third, BlockPart::light),
                               part(third, BlockPart::objective),
                               part(third, layout::eventIndex(0)),
                               part(third, BlockPart::deltaRef),
                               "\xffpsibase-storage-format",
                           });
      auto s     = raw.start_write_session();
      auto top   = s->get_top_root();
      auto bytes = s->get(top, layout::blockPartKey(idBytes(first), BlockPart::deltaRef));
      REQUIRE(bytes);
      std::vector<char> expected(refOfFirst.id.begin(), refOfFirst.id.end());
      // 295, little-endian
      for (int byte : {0x27, 0x01, 0, 0, 0, 0, 0, 0})
         expected.push_back(static_cast<char>(byte));
      CHECK(*bytes == expected);
      // the same bytes as the packed StateDeltaRef
      CHECK(*bytes == psio::to_pssz(refOfFirst));
      bytes = s->get(top, layout::blockPartKey(idBytes(third), BlockPart::deltaRef));
      REQUIRE(bytes);
      CHECK(*bytes == psio::to_pssz(refOfThird));
   }
   // Opened again, the references are those written. Pruning takes an
   // entry's reference with the entry and leaves the others.
   {
      SharedDatabase shared(path, config, psibase::storage::open_mode::read_write);
      auto           writer = shared.createWriter();
      CHECK(shared.getDeltaRef(*writer, first) == refOfFirst);
      CHECK(!shared.getDeltaRef(*writer, second));
      CHECK(shared.getDeltaRef(*writer, third) == refOfThird);
      shared.removeRevisions(*writer, third);
      CHECK(!shared.getRevision(*writer, first));
      CHECK(!shared.getDeltaRef(*writer, first));
      CHECK(!shared.getRevision(*writer, second));
      CHECK(shared.getRevision(*writer, third));
      CHECK(shared.getDeltaRef(*writer, third) == refOfThird);
   }
   {
      psibase::storage::database raw(path / "state", config,
                                     psibase::storage::open_mode::read_write);
      CHECK(keysOf(raw) == std::vector<std::string>{
                               std::string(1, '\0'),
                               part(third, BlockPart::light),
                               part(third, BlockPart::objective),
                               part(third, layout::eventIndex(0)),
                               part(third, BlockPart::deltaRef),
                               "\xffpsibase-storage-format",
                           });
   }
}

TEST_CASE("psitri retained revision pruning preserves valid descendants", "[storage][psitri]")
{
   SharedDatabase shared(directory("prune"), config, psibase::storage::open_mode::create_new);
   auto           writer = shared.createWriter();
   auto           first  = revision(shared, writer, blockId(1), {}, "first");
   auto           second = revision(shared, writer, blockId(2), blockId(1), "second");
   auto           third  = revision(shared, writer, blockId(3), blockId(2), "third");
   auto           orphan = revision(shared, writer, blockId(3, 1), blockId(1), "orphan");
   shared.setHead(*writer, third);
   shared.removeRevisions(*writer, blockId(2));
   REQUIRE_FALSE(shared.getRevision(*writer, blockId(1)));
   REQUIRE(shared.getRevision(*writer, blockId(2)));
   REQUIRE(shared.getRevision(*writer, blockId(3)));
   REQUIRE_FALSE(shared.getRevision(*writer, blockId(3, 1)));
   Database retained(shared, first);
   auto     read = retained.startRead();
   REQUIRE(value(retained, DbId::service) == "first");
}

TEST_CASE("psitri head and its stored revision agree across pruning and reopen",
          "[storage][psitri][pruning]")
{
   auto path      = directory("prune-head");
   auto checkHead = [](SharedDatabase& shared)
   {
      auto writer = shared.createWriter();
      auto stored = shared.getRevision(*writer, blockId(1));
      REQUIRE(stored);
      for (auto revision : {shared.getHead(), stored})
      {
         Database db(shared, revision);
         auto     read = db.startRead();
         CHECK(value(db, DbId::service) == "first");
      }
   };
   {
      SharedDatabase shared(path, config, psibase::storage::open_mode::create_new);
      auto           writer = shared.createWriter();
      auto           first  = revision(shared, writer, blockId(1), {}, "first");
      auto           second = revision(shared, writer, blockId(2), blockId(1), "second");
      shared.setHead(*writer, second);
      SECTION("select a retained revision after pruning its entry")
      {
         shared.removeRevisions(*writer, blockId(2));
         REQUIRE_FALSE(shared.getRevision(*writer, blockId(1)));
         shared.setHead(*writer, first);
      }
      SECTION("select a retained revision after replacing its entry")
      {
         revision(shared, writer, blockId(1), {}, "replacement");
         shared.setHead(*writer, first);
      }
      SECTION("pruning cannot remove the named head")
      {
         shared.setHead(*writer, first);
         shared.removeRevisions(*writer, blockId(2));
      }
      SECTION("a foreign revision is rejected before changing the head")
      {
         shared.setHead(*writer, first);
         SharedDatabase other(directory("foreign-head"), config,
                              psibase::storage::open_mode::create_new);
         auto           foreign = revision(other, other.createWriter(), blockId(2), {}, "foreign");
         REQUIRE_THROWS(shared.setHead(*writer, foreign));
      }
      checkHead(shared);
   }
   SharedDatabase reopened(path, config, psibase::storage::open_mode::read_write);
   checkHead(reopened);
}

TEST_CASE("cancelled requests cannot publish cached roots, sockets or callbacks",
          "[storage][psitri][accounting]")
{
   SharedDatabase shared(directory("cancelled"), config, psibase::storage::open_mode::create_new);
   auto           writer = shared.createWriter();
   auto           parent = revision(shared, writer, blockId(1), {}, "parent");
   shared.setHead(*writer, parent);
   auto pending = revision(shared, writer, blockId(2), blockId(1), "pending");
   auto request = std::make_shared<accounting::Request>([] { return true; });
   {
      accounting::Scope scope(request);
      request->cancel();
      REQUIRE_THROWS_AS(shared.setHead(*writer, pending), accounting::Cancelled);
   }
   {
      Database db(shared, shared.getHead());
      auto     read = db.startRead();
      REQUIRE(value(db, DbId::service) == "parent");
   }
   auto sockets = std::make_shared<Sockets>(shared);
   auto socket  = std::make_shared<TestSocket>();
   sockets->add(*writer, socket);
   SocketAutoCloseSet closing;
   unsigned           callbacks = 0;
   DatabaseCallbacks  functions;
   functions.nextTransaction = [&] { ++callbacks; };
   shared.setCallbacks(&functions);
   Database db(shared, shared.getHead());
   auto     session = db.startWrite(writer);
   db.checkoutSubjective();
   const auto flag = static_cast<std::uint32_t>(SocketFlags::notifyClose);
   REQUIRE(db.socketSetFlags(socket->id, flag, flag, *sockets, closing) == 0);
   db.setCallbackFlags(DatabaseCallbacks::nextTransactionFlag);
   auto cancelled = std::make_shared<accounting::Request>([] { return true; });
   {
      accounting::Scope scope(cancelled);
      cancelled->cancel();
      REQUIRE_THROWS_AS(db.commitSubjective(*sockets, closing), accounting::Cancelled);
   }
   REQUIRE_FALSE(socket->notifyClose);
   REQUIRE(callbacks == 0);
   db.abortSubjective();
   shared.setCallbacks(nullptr);
}

TEST_CASE("accepted subjective effects finish before deferred cancellation is reported",
          "[storage][psitri][accounting]")
{
   SharedDatabase shared(directory("accepted"), config, psibase::storage::open_mode::create_new);
   auto           writer  = shared.createWriter();
   auto           sockets = std::make_shared<Sockets>(shared);
   auto           socket  = std::make_shared<TestSocket>();
   sockets->add(*writer, socket);
   SocketAutoCloseSet closing;
   auto               request   = std::make_shared<accounting::Request>([] { return true; });
   unsigned           callbacks = 0;
   DatabaseCallbacks  functions;
   functions.nextTransaction = [&]
   {
      ++callbacks;
      request->cancel();
   };
   shared.setCallbacks(&functions);
   Database db(shared, shared.emptyRevision());
   auto     session = db.startWrite(writer);
   db.checkoutSubjective();
   const auto flag = static_cast<std::uint32_t>(SocketFlags::notifyClose);
   REQUIRE(db.socketSetFlags(socket->id, flag, flag, *sockets, closing) == 0);
   put(db, DbId::subjective, "accepted");
   db.setCallbackFlags(DatabaseCallbacks::nextTransactionFlag);
   {
      accounting::Scope scope(request);
      REQUIRE_THROWS_AS(db.commitSubjective(*sockets, closing), accounting::Cancelled);
   }
   REQUIRE(socket->notifyClose);
   REQUIRE(callbacks == 1);
   auto committed = shared.kvGetSubjective(*writer, DbId::subjective, span("contract"));
   REQUIRE(committed);
   REQUIRE(std::string(committed->begin(), committed->end()) == "accepted");
   // The section ended when it was published: nothing is left to abandon.
   REQUIRE_THROWS(db.abortSubjective());
   shared.setCallbacks(nullptr);
}

TEST_CASE("psitri node files remain outside the identified native store", "[storage][psitri]")
{
   auto path = directory("node-layout");
   std::filesystem::create_directories(path);
   {
      std::ofstream file(path / "config");
      file << "database-cache-policy = disabled\n";
   }
   {
      std::ofstream file(path / "node.log");
      file << "existing node log\n";
   }
   {
      SharedDatabase shared(path, config, psibase::storage::open_mode::create_new);
      CHECK(shared.directory() == std::filesystem::absolute(path / "state").lexically_normal());
      CHECK(std::filesystem::exists(path / "state" / "psibase-storage-format"));
      auto writer = shared.createWriter();
      shared.kvPutSubjective(*writer, DbId::subjective, span("layout"), span("preserved"));
   }
   {
      SharedDatabase reopened(path, config, psibase::storage::open_mode::read_only);
      auto           writer = reopened.createWriter();
      REQUIRE(reopened.kvGetSubjective(*writer, DbId::subjective, span("layout")));
   }
   auto read = [](const std::filesystem::path& file)
   {
      std::ifstream input(file);
      return std::string(std::istreambuf_iterator<char>(input), {});
   };
   CHECK(read(path / "config") == "database-cache-policy = disabled\n");
   CHECK(read(path / "node.log") == "existing node log\n");
}

TEST_CASE("a store capped below its configured size is told apart and named in one warning",
          "[storage][psitri]")
{
   constexpr std::uint64_t MiB = std::uint64_t{1} << 20, GiB = MiB << 10;
   using psibase::storage::capped_store_warning;
   auto path        = directory("capped");
   auto bounded     = config;
   bounded.max_bytes = GiB;  // database-max-size: the store asks for 64 GiB
   {
      SharedDatabase db(path, bounded, psibase::storage::open_mode::create);
      const auto     a = db.storageAddressSpace();
      CHECK(a.asked == 64 * GiB);
      CHECK(a.granted == 64 * GiB);
      CHECK(a.configured == GiB);
      CHECK_FALSE(capped_store_warning(a));
   }
   {
      // The system refuses anything above 20 GiB (the engine's seam, for
      // stores opened on this thread): the store halves what it asks for.
      // 16 GiB still hold the 1 GiB limit, so this is not the condition.
      sal::block_allocator::testing_refuse_address_space_above(20 * GiB);
      SharedDatabase db(path, bounded, psibase::storage::open_mode::read_write);
      sal::block_allocator::testing_refuse_address_space_above(0);
      const auto a = db.storageAddressSpace();
      CHECK(a.asked == 64 * GiB);
      CHECK(a.granted == 16 * GiB);
      CHECK_FALSE(capped_store_warning(a));
   }
   {
      // Granted less than was asked and less than the configured size
      sal::block_allocator::testing_refuse_address_space_above(512 * MiB);
      SharedDatabase db(path, bounded, psibase::storage::open_mode::read_write);
      sal::block_allocator::testing_refuse_address_space_above(0);
      const auto a = db.storageAddressSpace();
      CHECK(a.asked == 64 * GiB);
      CHECK(a.granted == 512 * MiB);
      CHECK(a.configured == GiB);
      const auto warning = capped_store_warning(a);
      REQUIRE(warning);
      CHECK(*warning ==
            "The database is capped below its configured size: the system granted 512 MiB of "
            "address space where 65536 MiB were asked for, and database-max-size is 1024 MiB. "
            "It cannot grow past 512 MiB while this node runs");
      // and the store works
      auto writer = db.createWriter();
      CHECK(revision(db, writer, blockId(1), Checksum256{}, "capped"));
   }
   // Each half of the condition alone is not it
   CHECK_FALSE(capped_store_warning({.asked = 8 * GiB, .granted = 8 * GiB, .configured = 32 * GiB}));
   CHECK_FALSE(capped_store_warning({.asked = 8 * GiB, .granted = 4 * GiB, .configured = 4 * GiB}));
   CHECK(capped_store_warning({.asked = 8 * GiB, .granted = 4 * GiB, .configured = 4 * GiB + 1}));
}

TEST_CASE("psitri refuses prior root-level storage layouts before creating state",
          "[storage][psitri]")
{
   for (const char* marker : {"db", "psibase-storage-format", "roots", "segs"})
   {
      auto path = directory("previous-layout");
      std::filesystem::create_directories(path);
      {
         std::ofstream file(path / marker);
         file << "preserved prior store\n";
      }
      CHECK_THROWS_WITH(SharedDatabase(path, config, psibase::storage::open_mode::create),
                        "Database uses a previous storage layout; use a fresh chain directory");
      CHECK_FALSE(std::filesystem::exists(path / "state"));
      std::ifstream file(path / marker);
      CHECK(std::string(std::istreambuf_iterator<char>(file), {}) == "preserved prior store\n");
   }
}

TEST_CASE("psitri empty temporary paths use and clean up the system temporary directory",
          "[storage][psitri]")
{
   std::filesystem::path temporary;
   {
      SharedDatabase shared({}, config, psibase::storage::open_mode::temporary);
      temporary = shared.directory();
      CHECK(std::filesystem::weakly_canonical(temporary.parent_path()) ==
            std::filesystem::weakly_canonical(std::filesystem::temp_directory_path()));
      CHECK(std::filesystem::exists(temporary / "psibase-storage-format"));
   }
   CHECK_FALSE(std::filesystem::exists(temporary));
}

// ---- concurrent sections on the node-local databases ----------------------
//
// These tests state what concurrent writers of the node-local (subjective)
// databases may rely on, in terms of what is in the database afterwards:
// rows of different writers are all there, and a read-modify-write of a
// shared row loses no update. They say nothing about HOW a conflict is
// handled (a commit refused and the section run again, or a writer waiting
// for a lock), so they hold for the optimistic scheme with key ranges and
// for a write lock alike (gofractally/psibase#2274, #2276). Every section
// is written the way a service runs one: the body is repeated until the
// commit is accepted.
//
// NEEDS ADAPTATION if the way a refused section is reported changes: the
// loops below expect commitSubjective() to return false and to leave the
// section open on the current state. Nothing else here depends on the
// mechanism.
namespace
{
   // One thread's access to a shared database
   struct NodeLocalWriter
   {
      WriterPtr          writer;
      Sockets            sockets;
      SocketAutoCloseSet closing;
      Database           db;
      Database::Session  session;
      std::uint64_t      refused = 0;
      explicit NodeLocalWriter(SharedDatabase& shared)
          : writer(shared.createWriter()),
            sockets(shared),
            db(shared, shared.emptyRevision()),
            session(db.startWrite(writer))
      {
      }
      // Runs body as one section, again for as long as its commit is refused
      template <typename F>
      void section(F&& body)
      {
         db.checkoutSubjective();
         while (true)
         {
            body(db);
            if (db.commitSubjective(sockets, closing))
               break;
            ++refused;
         }
      }
   };
   std::string nodeLocalKeyOf(const std::optional<Database::KVResult>& r)
   {
      return r ? std::string(r->key.begin(), r->key.end()) : std::string();
   }
   std::string tableKey(std::uint64_t id)
   {
      char buffer[32];
      std::snprintf(buffer, sizeof(buffer), "t/%010llu", (unsigned long long)id);
      return buffer;
   }
   // All rows with a prefix, as the published state has them
   std::vector<std::pair<std::string, std::string>> rowsWithPrefix(SharedDatabase&  shared,
                                                                   std::string_view prefix)
   {
      std::vector<std::pair<std::string, std::string>> result;
      NodeLocalWriter                                  reader(shared);
      reader.db.checkoutSubjective();
      std::string key(prefix);
      while (auto row = reader.db.kvGreaterEqualRaw(DbId::subjective, span(key), prefix.size()))
      {
         result.emplace_back(std::string(row->key.begin(), row->key.end()),
                             std::string(row->value.begin(), row->value.end()));
         key = result.back().first + '\0';
      }
      reader.db.abortSubjective();
      return result;
   }
}  // namespace

TEST_CASE("a node-local section sees what earlier sections committed and nothing of aborted ones",
          "[storage][psitri][node-local]")
{
   SharedDatabase  shared(directory("node-local-sequence"), config,
                          psibase::storage::open_mode::create_new);
   NodeLocalWriter first(shared), second(shared);
   first.section([](Database& db) { put(db, DbId::subjective, "first", "a"); });
   // another writer's next section sees the row
   second.db.checkoutSubjective();
   REQUIRE(value(second.db, DbId::subjective, "a") == "first");
   put(second.db, DbId::subjective, "aborted", "b");
   put(second.db, DbId::subjective, "aborted", "a");
   second.db.abortSubjective();
   // nothing of the aborted section is there
   first.section(
       [](Database& db)
       {
          REQUIRE(value(db, DbId::subjective, "a") == "first");
          REQUIRE(value(db, DbId::subjective, "b") == "<missing>");
          put(db, DbId::subjective, "first", "c");
       });
   second.section(
       [](Database& db)
       {
          REQUIRE(value(db, DbId::subjective, "c") == "first");
          put(db, DbId::subjective, "second", "b");
          db.kvRemoveRaw(DbId::subjective, span("c"));
       });
   first.section(
       [](Database& db)
       {
          REQUIRE(value(db, DbId::subjective, "a") == "first");
          REQUIRE(value(db, DbId::subjective, "b") == "second");
          REQUIRE(value(db, DbId::subjective, "c") == "<missing>");
       });
   REQUIRE(first.refused == 0);
   REQUIRE(second.refused == 0);
}

TEST_CASE("node-local sections of different threads on rows of their own do not interfere",
          "[storage][psitri][node-local]")
{
   SharedDatabase     shared(directory("node-local-disjoint"), config,
                             psibase::storage::open_mode::create_new);
   constexpr unsigned threads = 4, rounds = 200;
   std::atomic<std::uint64_t> refused{0};
   std::atomic<bool>          failed{false};
   std::vector<std::thread>   workers;
   for (unsigned t = 0; t < threads; ++t)
      workers.emplace_back(
          [&, t]
          {
             try
             {
                NodeLocalWriter w(shared);
                auto            name = std::string(1, char('a' + t));
                for (unsigned i = 0; i < rounds; ++i)
                   w.section(
                       [&](Database& db)
                       {
                          // Rows of this thread only, in several places of
                          // the key space, between the rows of the others:
                          // a put, a counter read and written, a new row
                          // and a look at the last row of its own table.
                          put(db, DbId::subjective, std::to_string(i), "0-" + name);
                          auto counter = value(db, DbId::subjective, "A-" + name);
                          auto n       = counter == "<missing>" ? 0 : std::stoul(counter);
                          put(db, DbId::subjective, std::to_string(n + 1), "A-" + name);
                          auto last = nodeLocalKeyOf(db.kvMaxRaw(DbId::subjective, span("z-" + name + "/")));
                          put(db, DbId::subjective, last, "z-" + name + "/" + tableKey(i));
                          // and a row that comes and goes
                          if (i % 2 == 0)
                             put(db, DbId::subjective, "temporary", "m-" + name);
                          else
                             db.kvRemoveRaw(DbId::subjective, span("m-" + name));
                       });
                refused += w.refused;
             }
             catch (...)
             {
                failed = true;
             }
          });
   for (auto& w : workers)
      w.join();
   REQUIRE_FALSE(failed);
   NodeLocalWriter check(shared);
   check.section(
       [&](Database& db)
       {
          for (unsigned t = 0; t < threads; ++t)
          {
             auto name = std::string(1, char('a' + t));
             INFO("thread " << name);
             // every section of the thread took effect exactly once
             CHECK(value(db, DbId::subjective, "A-" + name) == std::to_string(rounds));
             CHECK(value(db, DbId::subjective, "0-" + name) == std::to_string(rounds - 1));
             // rounds is even: the last section removed the row
             CHECK(value(db, DbId::subjective, "m-" + name) == "<missing>");
          }
       });
   for (unsigned t = 0; t < threads; ++t)
   {
      auto name = std::string(1, char('a' + t));
      INFO("thread " << name);
      auto rows = rowsWithPrefix(shared, "z-" + name + "/");
      REQUIRE(rows.size() == rounds);
      for (unsigned i = 0; i < rounds; ++i)
      {
         CHECK(rows[i].first == "z-" + name + "/" + tableKey(i));
         // each row holds the key that was last when it was written: the
         // thread saw its own earlier sections, in order, and no row of
         // another thread
         CHECK(rows[i].second == (i ? "z-" + name + "/" + tableKey(i - 1) : std::string()));
      }
   }
   // Not asserted, because it is a property of the mechanism and not of the
   // result: none of these sections touches a row of another thread, so
   // with exact conflict detection, or with a write lock, none of them has
   // to be run twice because of what another thread wrote.
   if (refused)
      WARN(threads * rounds << " sections on rows of their own were refused and run again "
                            << refused.load() << " times");
}

TEST_CASE("node-local sections of different threads on the same rows lose no update",
          "[storage][psitri][node-local]")
{
   SharedDatabase     shared(directory("node-local-shared"), config,
                             psibase::storage::open_mode::create_new);
   constexpr unsigned threads = 4, rounds = 200;
   std::atomic<std::uint64_t> refused{0};
   std::atomic<bool>          failed{false};
   std::vector<std::thread>   workers;
   for (unsigned t = 0; t < threads; ++t)
      workers.emplace_back(
          [&, t]
          {
             try
             {
                NodeLocalWriter w(shared);
                auto            name = std::string(1, char('a' + t));
                for (unsigned i = 0; i < rounds; ++i)
                   w.section(
                       [&](Database& db)
                       {
                          // a row of this thread, below the shared rows
                          put(db, DbId::subjective, std::to_string(i), "B-" + name);
                          // One row that every section reads and rewrites,
                          // the way a single statistics row is kept
                          auto counter = value(db, DbId::subjective, "counter");
                          auto n       = counter == "<missing>" ? 0 : std::stoul(counter);
                          put(db, DbId::subjective, std::to_string(n + 1), "counter");
                          // The next id of a table taken from its last row,
                          // the way a queue of runs is appended to
                          auto          last = nodeLocalKeyOf(db.kvMaxRaw(DbId::subjective, span("t/")));
                          std::uint64_t id   = last.empty() ? 1 : std::stoull(last.substr(2)) + 1;
                          put(db, DbId::subjective, name, tableKey(id));
                          // and a row of this thread above them
                          put(db, DbId::subjective, std::to_string(i), "y-" + name);
                       });
                refused += w.refused;
             }
             catch (...)
             {
                failed = true;
             }
          });
   for (auto& w : workers)
      w.join();
   REQUIRE_FALSE(failed);
   NodeLocalWriter check(shared);
   check.section(
       [&](Database& db)
       {
          // N threads times M increments: no section wrote over an
          // increment it had not seen
          CHECK(value(db, DbId::subjective, "counter") == std::to_string(threads * rounds));
          for (unsigned t = 0; t < threads; ++t)
          {
             auto name = std::string(1, char('a' + t));
             INFO("thread " << name);
             CHECK(value(db, DbId::subjective, "B-" + name) == std::to_string(rounds - 1));
             CHECK(value(db, DbId::subjective, "y-" + name) == std::to_string(rounds - 1));
          }
       });
   // Every section appended exactly one row: the ids are 1..N*M without a
   // gap and without two sections having taken the same one, and each
   // thread has its M rows.
   auto rows = rowsWithPrefix(shared, "t/");
   REQUIRE(rows.size() == threads * rounds);
   std::map<std::string, unsigned> perThread;
   for (std::size_t i = 0; i < rows.size(); ++i)
   {
      CHECK(rows[i].first == tableKey(i + 1));
      ++perThread[rows[i].second];
   }
   REQUIRE(perThread.size() == threads);
   for (const auto& [name, count] : perThread)
   {
      INFO("thread " << name);
      CHECK(count == rounds);
   }
   // How often a section had to be run again is the mechanism's business;
   // these sections really do conflict.
   INFO("sections refused and run again: " << refused.load());
   SUCCEED();
}


// gofractally/psibase#2311: the history index of a block is built by a
// thread of its own, with an engine write session of its own, while the
// chain's thread builds the block's state. The chain's writer then stores
// the tree the other session committed in the block's revision.
namespace
{
   // On a thread of its own: `base`'s history database with `key` added,
   // built with an owned writer.
   ConstRevisionPtr indexOnOwnThread(SharedDatabase&  shared,
                                     ConstRevisionPtr base,
                                     std::string_view key,
                                     std::string_view v)
   {
      ConstRevisionPtr   result;
      std::exception_ptr error;
      std::thread        thread(
          [&]
          {
             try
             {
                auto     writer = shared.createWriter();
                auto     owned  = shared.createOwnedWriter();
                Database db(shared, base);
                auto     session = db.startWrite(writer);
                db.setOwnedWriter(DbId::writeOnly, owned);
                put(db, DbId::writeOnly, v, key);
                result = db.getModifiedRevision();
             }
             catch (...)
             {
                error = std::current_exception();
             }
          });
      thread.join();
      if (error)
         std::rethrow_exception(error);
      return result;
   }

   // A block on `base`: state written here, the index built on another
   // thread meanwhile and adopted; this session's own change to the
   // history database goes on top of the adopted tree.
   ConstRevisionPtr blockWithIndex(SharedDatabase&    shared,
                                   WriterPtr          writer,
                                   ConstRevisionPtr   base,
                                   const Checksum256& id,
                                   std::string_view   name)
   {
      Database db(shared, base);
      auto     session = db.startWrite(writer);
      db.deferFold(DbId::writeOnly);
      put(db, DbId::service, name, "state-" + std::string(name));
      put(db, DbId::writeOnly, name, "chain-" + std::string(name));
      auto index = indexOnOwnThread(shared, base, "event-" + std::string(name), name);
      // Reading the block before it is finished sees this session's changes
      REQUIRE(value(db, DbId::writeOnly, "chain-" + std::string(name)) == name);
      db.adoptRoot(DbId::writeOnly, index);
      return session.writeRevision(id);
   }

   void checkBlock(SharedDatabase&                 shared,
                   ConstRevisionPtr                revision,
                   std::vector<std::string_view>   present,
                   std::vector<std::string_view>   absent)
   {
      Database db(shared, revision);
      auto     session = db.startRead();
      for (auto name : present)
      {
         INFO(name);
         CHECK(value(db, DbId::service, "state-" + std::string(name)) == name);
         CHECK(value(db, DbId::writeOnly, "event-" + std::string(name)) == name);
         CHECK(value(db, DbId::writeOnly, "chain-" + std::string(name)) == name);
      }
      for (auto name : absent)
      {
         INFO(name);
         CHECK(value(db, DbId::service, "state-" + std::string(name)) == "<missing>");
         CHECK(value(db, DbId::writeOnly, "event-" + std::string(name)) == "<missing>");
         CHECK(value(db, DbId::writeOnly, "chain-" + std::string(name)) == "<missing>");
      }
   }
}  // namespace

TEST_CASE("a tree committed by another thread's own session is stored in a revision",
          "[storage][psitri][owned]")
{
   auto path = directory("owned-writer");
   {
      SharedDatabase shared(path, config, psibase::storage::open_mode::create_new);
      auto           writer = shared.createWriter();

      auto one = blockWithIndex(shared, writer, shared.emptyRevision(), blockId(1), "one");
      checkBlock(shared, one, {"one"}, {"two-a", "two-b"});

      // Two blocks on one parent, each with an index of its own
      auto twoA = blockWithIndex(shared, writer, one, blockId(2, 0), "two-a");
      auto twoB = blockWithIndex(shared, writer, one, blockId(2, 1), "two-b");
      checkBlock(shared, twoA, {"one", "two-a"}, {"two-b"});
      checkBlock(shared, twoB, {"one", "two-b"}, {"two-a"});
      // The parent is as it was
      checkBlock(shared, one, {"one"}, {"two-a", "two-b"});

      // One more on a fork: the index continues from a tree the chain's
      // writer stored and the other session built
      auto three = blockWithIndex(shared, writer, twoB, blockId(3, 1), "three");
      checkBlock(shared, three, {"one", "two-b", "three"}, {"two-a"});
      shared.setHead(*writer, three);
   }
   {
      // From disk
      SharedDatabase shared(path, config, psibase::storage::open_mode::read_only);
      checkBlock(shared, shared.getHead(), {"one", "two-b", "three"}, {"two-a"});
   }
   {
      SharedDatabase shared(path, config, psibase::storage::open_mode::create);
      auto           writer = shared.createWriter();
      checkBlock(shared, shared.getRevision(*writer, blockId(2, 0)), {"one", "two-a"}, {"two-b"});
      checkBlock(shared, shared.getRevision(*writer, blockId(3, 1)), {"one", "two-b", "three"},
                 {"two-a"});
      // And goes on after a restart
      auto four = blockWithIndex(shared, writer, shared.getHead(), blockId(4, 1), "four");
      checkBlock(shared, four, {"one", "two-b", "three", "four"}, {"two-a"});
   }
}

namespace
{
   // A socket that records what it is sent and with which block
   struct HeldSocket : AutoCloseSocket
   {
      std::vector<std::string>*  log;
      std::string                name;
      explicit HeldSocket(std::vector<std::string>* log, std::string name)
          : log(log), name(std::move(name))
      {
      }
      void send(Writer&, std::span<const char>, std::uint32_t) override {}
      void sendAt(Writer&, std::span<const char> data, std::uint32_t, const HeadBlock* head) override
      {
         auto stamp = head ? (*head)() : std::optional<BlockStamp>{};
         log->push_back(name + ":" + std::string(data.begin(), data.end()) + "@" +
                        (stamp ? std::to_string(stamp->blockNum) : std::string("-")));
      }
      void       sendLost(Writer&) override { log->push_back(name + ":lost"); }
      SocketInfo info() const override { return HttpSocketInfo{}; }
      void onClose(const std::optional<std::string>&) noexcept override
      {
         log->push_back(name + ":closed");
      }
   };
}  // namespace

TEST_CASE("what is sent in the callback of a block waits for the block to be the head",
          "[storage][psitri][sockets]")
{
   // gofractally/psibase#2419, packages/system/Transact/PUSH-LEVELS.md N1/N3
   SharedDatabase shared(directory("hold"), config, psibase::storage::open_mode::create_new);
   auto           writer  = shared.createWriter();
   auto           sockets = std::make_shared<Sockets>(shared);
   std::vector<std::string> log;
   auto a = std::make_shared<HeldSocket>(&log, "a");
   auto b = std::make_shared<HeldSocket>(&log, "b");
   auto c = std::make_shared<HeldSocket>(&log, "c");
   for (auto& socket : {a, b, c})
      sockets->add(*writer, socket);
   auto send = [&](const std::shared_ptr<HeldSocket>& socket, std::string_view text, BlockNum head)
   {
      HeadBlock at = [&] { return std::optional{BlockStamp{head, blockId(head, 1)}}; };
      REQUIRE(sockets->send(*writer, socket->id, std::span<const char>{text.data(), text.size()}, 0,
                            &at) == 0);
   };
   auto idOn = [](std::uint8_t fork)
   { return [fork](BlockNum num) { return blockId(num, fork); }; };
   using Log = std::vector<std::string>;

   // Outside the callback of a block nothing is kept
   send(a, "now", 4);
   CHECK(log == Log{"a:now@4"});
   log.clear();

   // In it everything is, in order; and a socket that the service lets go
   // of when it has answered is not closed before it was sent to
   sockets->holdForBlock(5, blockId(5, 1));
   send(a, "one", 5);
   send(b, "two", 5);
   send(a, "three", 5);
   {
      SocketAutoCloseSet owner;
      const auto flags = static_cast<std::uint32_t>(SocketFlags::autoClose) |
                         static_cast<std::uint32_t>(SocketFlags::lockClose);
      REQUIRE(sockets->setFlags(b->id, flags, flags, &owner, nullptr) == 0);
      owner.close(*writer, *sockets);
   }
   sockets->endBlockHold();
   // Another thread's sends are not this block's
   std::thread([&] { send(c, "other thread", 4); }).join();
   CHECK(log == Log{"c:other thread@4"});
   log.clear();
   CHECK(sockets->blockHoldSize() == 3);

   // A head below the block: they stay
   sockets->releaseBlockHold(*writer, 4, idOn(1));
   CHECK(log.empty());
   // The block is the head: sent in the order given, stamped with it, and
   // the socket that was let go of closes after its reply
   sockets->releaseBlockHold(*writer, 5, idOn(1));
   CHECK(log == Log{"a:one@5", "b:two@5", "b:closed", "a:three@5"});
   CHECK(sockets->blockHoldSize() == 0);
   log.clear();

   // Another block is published at that number: each socket is told once,
   // in place of what it was sent; what was said in a later block stays
   sockets->holdForBlock(6, blockId(6, 1));
   send(a, "x", 6);
   send(a, "y", 6);
   send(c, "z", 6);
   sockets->endBlockHold();
   sockets->holdForBlock(8, blockId(8, 2));
   send(c, "later", 8);
   sockets->endBlockHold();
   sockets->releaseBlockHold(*writer, 7, idOn(2));
   CHECK(log == Log{"a:lost", "c:lost"});
   CHECK(sockets->blockHoldSize() == 1);
   log.clear();
   sockets->releaseBlockHold(*writer, 8, idOn(2));
   CHECK(log == Log{"c:later@8"});

   // What is still kept when the node stops goes with the sockets
   sockets->holdForBlock(9, blockId(9, 2));
   send(a, "never", 9);
   sockets->endBlockHold();
   sockets->shutdown();
}

// ---- The databases of index threads 1 to 3 -------------------------------
// rust/node/psinode-native/INDEX-THREADS.md: "The three databases" and
// "Snapshots and the signed state checksum".

namespace
{
   std::vector<char> unhexBytes(std::string_view text)
   {
      std::vector<char> result;
      auto digit = [](char c) -> unsigned { return c <= '9' ? c - '0' : (c | 0x20) - 'a' + 10; };
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(digit(text[i]) << 4 | digit(text[i + 1])));
      return result;
   }
   std::vector<std::string> splitText(const std::string& line, char separator)
   {
      std::vector<std::string> fields;
      for (std::size_t begin = 0;;)
      {
         auto end = line.find(separator, begin);
         fields.push_back(line.substr(begin, end - begin));
         if (end == std::string::npos)
            return fields;
         begin = end + 1;
      }
   }
   // The `events-root` lines of the Rust node's vectors: the rows of a
   // database (key=value, in hex) and the root of it.
   struct EventsRootVector
   {
      std::vector<std::pair<std::vector<char>, std::vector<char>>> rows;
      Checksum256                                                  root;
   };
   std::vector<EventsRootVector> eventsRootVectors()
   {
      std::ifstream in{PSIBASE_INDEX_BYTES_VECTORS};
      REQUIRE(in.good());
      std::vector<EventsRootVector> result;
      for (std::string line; std::getline(in, line);)
      {
         auto fields = splitText(line, '\t');
         if (fields[0] != "events-root")
            continue;
         REQUIRE(fields.size() == 3);
         EventsRootVector v;
         if (fields[1] != "-")
            for (const auto& row : splitText(fields[1], ','))
            {
               auto parts = splitText(row, '=');
               REQUIRE(parts.size() == 2);
               v.rows.emplace_back(unhexBytes(parts[0]), unhexBytes(parts[1]));
            }
         auto root = unhexBytes(fields[2]);
         REQUIRE(root.size() == v.root.size());
         std::memcpy(v.root.data(), root.data(), root.size());
         result.push_back(std::move(v));
      }
      return result;
   }
}  // namespace

TEST_CASE("the databases of index threads 1 to 3 are parts of a block's state",
          "[storage][psitri][events]")
{
   auto       path  = directory("events");
   const auto first = blockId(1), second = blockId(2), fork = blockId(2, 1);
   const DbId events[] = {DbId::events1, DbId::events2, DbId::events3};
   {
      SharedDatabase shared(path, config, psibase::storage::open_mode::create_new);
      auto           writer = shared.createWriter();
      auto           one    = revision(shared, writer, first, blockId(0), "block-1");
      shared.setHead(*writer, one);
      {
         // A state no index thread wrote to: the three are empty
         Database db(shared, one);
         auto     reading = db.startRead();
         for (auto id : events)
            CHECK(value(db, id) == "<missing>");
      }
      // The second block: the same key in each of the three, in writeOnly
      // (index thread 0, not state) and in `service`: five databases.
      Database db(shared, one);
      auto     session = db.startWrite(writer);
      put(db, DbId::service, "block-2");
      put(db, DbId::writeOnly, "thread-0");
      put(db, DbId::events1, "thread-1");
      put(db, DbId::events3, "thread-3");
      put(db, DbId::events3, "more", "other");
      // read in the session that wrote them
      CHECK(value(db, DbId::events1) == "thread-1");
      CHECK(value(db, DbId::events2) == "<missing>");
      CHECK(value(db, DbId::events3) == "thread-3");
      {
         // a nested session that is abandoned takes its rows with it
         auto nested = db.startWrite(writer);
         put(db, DbId::events2, "abandoned");
         db.kvRemoveRaw(DbId::events1, span("contract"));
         CHECK(value(db, DbId::events2) == "abandoned");
         CHECK(value(db, DbId::events1) == "<missing>");
      }
      CHECK(value(db, DbId::events2) == "<missing>");
      CHECK(value(db, DbId::events1) == "thread-1");
      auto two = session.writeRevision(second);

      // A fork of the second block, on the first: its own rows
      Database other(shared, one);
      auto     otherSession = other.startWrite(writer);
      put(other, DbId::events2, "fork");
      auto forked = otherSession.writeRevision(fork);

      shared.setHead(*writer, two);
      Database again(shared, forked);
      auto     reading = again.startRead();
      CHECK(value(again, DbId::events1) == "<missing>");
      CHECK(value(again, DbId::events2) == "fork");
   }
   {
      // The store opened again: each block's state has what it had
      SharedDatabase shared(path, config, psibase::storage::open_mode::read_write);
      Database       db(shared, shared.getHead());
      auto           reading = db.startRead();
      CHECK(value(db, DbId::service) == "block-2");
      CHECK(value(db, DbId::writeOnly) == "thread-0");
      CHECK(value(db, DbId::events1) == "thread-1");
      CHECK(value(db, DbId::events2) == "<missing>");
      CHECK(value(db, DbId::events3) == "thread-3");
      CHECK(value(db, DbId::events3, "other") == "more");
      // in key order within one database, and never into the next
      auto next = db.kvGreaterEqualRaw(DbId::events3, span("contract"), 0);
      REQUIRE(next);
      CHECK(std::string(next->key.begin(), next->key.end()) == "contract");
      next = db.kvGreaterEqualRaw(DbId::events3, span("contract\1"), 0);
      REQUIRE(next);
      CHECK(std::string(next->key.begin(), next->key.end()) == "other");
      CHECK(!db.kvGreaterEqualRaw(DbId::events1, span("contract\1"), 0));

      auto before = shared.getRevision(*shared.createWriter(), first);
      REQUIRE(before);
      Database old(shared, before);
      auto     oldReading = old.startRead();
      for (auto id : events)
         CHECK(value(old, id) == "<missing>");
   }
}

// A database of an index thread that had rows and lost them all: what the
// entry of the block holds of it. No consensus byte hangs on it (the
// database reads empty either way, and both nodes decide by the same test
// of the tree); this says what is stored.
TEST_CASE("the part of an events database that lost all its rows", "[storage][psitri][events]")
{
   namespace layout = psibase::storage::layout;
   auto       path  = directory("events-emptied");
   const auto first = blockId(1), second = blockId(2), third = blockId(3);
   auto       idBytes = [](const Checksum256& id)
   {
      layout::BlockIdBytes result;
      std::memcpy(result.data(), id.data(), result.size());
      return result;
   };
   {
      SharedDatabase shared(path, config, psibase::storage::open_mode::create_new);
      auto           writer = shared.createWriter();
      auto           one    = revision(shared, writer, first, blockId(0), "block-1");
      shared.setHead(*writer, one);
      // Block 2 has a row in events1, block 3 removes it
      ConstRevisionPtr two;
      {
         Database db(shared, one);
         auto     session = db.startWrite(writer);
         put(db, DbId::events1, "thread-1");
         two = session.writeRevision(second);
      }
      {
         Database db(shared, two);
         auto     session = db.startWrite(writer);
         db.kvRemoveRaw(DbId::events1, span("contract"));
         CHECK(value(db, DbId::events1) == "<missing>");
         shared.setHead(*writer, session.writeRevision(third));
      }
      Database db(shared, shared.getHead());
      auto     reading = db.startRead();
      CHECK(value(db, DbId::events1) == "<missing>");
      CHECK(!db.kvGreaterEqualRaw(DbId::events1, span(""), 0));
   }
   psibase::storage::database raw(path / "state", config, psibase::storage::open_mode::read_write);
   auto                       s   = raw.start_write_session();
   auto                       top = s->get_top_root();
   // Whether the block's entry has the key of the part at all
   auto stored = [&](const Checksum256& id)
   {
      const auto        part = layout::blockPartKey(idBytes(id), layout::eventIndex(1));
      std::vector<char> key{part.begin(), part.end()}, found;
      return s->get_greater_equal(top, key, 0, &found, nullptr) && found == key;
   };
   CHECK(!stored(first));
   CHECK(stored(second));
   // The tree of a database whose last row was removed is the null tree:
   // the entry of that block has no key of the part, as the entry of a
   // block whose database never had a row.
   CHECK(!stored(third));
}

// A block's entry written again, by what gives a block a state without
// running it (a snapshot loaded where the block has an entry, a tester's
// commitState). A database of an index thread that had rows in the entry
// and has none in the state written has no part in the entry any more: the
// rows it had are not the state's again when the entry is read.
TEST_CASE("an entry written again loses the part of an events database that has no row",
          "[storage][psitri][events]")
{
   namespace layout = psibase::storage::layout;
   auto       path  = directory("events-rewritten");
   const auto first = blockId(1), second = blockId(2);
   {
      SharedDatabase shared(path, config, psibase::storage::open_mode::create_new);
      auto           writer = shared.createWriter();
      auto           one    = revision(shared, writer, first, blockId(0), "block-1");
      shared.setHead(*writer, one);
      // Block 2 has a row in each of the three
      ConstRevisionPtr two;
      {
         Database db(shared, one);
         auto     session = db.startWrite(writer);
         put(db, DbId::events1, "thread-1");
         put(db, DbId::events2, "thread-2");
         put(db, DbId::events3, "thread-3");
         two = session.writeRevision(second);
         shared.setHead(*writer, two);
      }
      // The state of block 2 written again: the database of thread 2
      // without its row, that of thread 3 with another, that of thread 1
      // as it was
      {
         Database db(shared, two);
         auto     session = db.startWrite(writer);
         db.kvRemoveRaw(DbId::events2, span("contract"));
         put(db, DbId::events3, "thread-3 again");
         shared.setHead(*writer, session.writeRevision(second));
      }
      // The entry read by the block's id
      auto byId = shared.getRevision(*writer, second);
      REQUIRE(byId);
      Database db(shared, byId);
      auto     reading = db.startRead();
      CHECK(value(db, DbId::events1) == "thread-1");
      CHECK(value(db, DbId::events2) == "<missing>");
      CHECK(!db.kvGreaterEqualRaw(DbId::events2, span(""), 0));
      CHECK(value(db, DbId::events3) == "thread-3 again");
   }
   {
      // The store opened again
      SharedDatabase shared(path, config, psibase::storage::open_mode::read_write);
      Database       db(shared, shared.getHead());
      auto           reading = db.startRead();
      CHECK(value(db, DbId::events1) == "thread-1");
      CHECK(value(db, DbId::events2) == "<missing>");
      CHECK(!db.kvGreaterEqualRaw(DbId::events2, span(""), 0));
      CHECK(value(db, DbId::events3) == "thread-3 again");
   }
   psibase::storage::database raw(path / "state", config, psibase::storage::open_mode::read_write);
   auto                       s   = raw.start_write_session();
   auto                       top = s->get_top_root();
   auto                       stored = [&](unsigned thread)
   {
      layout::BlockIdBytes id;
      std::memcpy(id.data(), second.data(), id.size());
      const auto        part = layout::blockPartKey(id, layout::eventIndex(thread));
      std::vector<char> key{part.begin(), part.end()}, found;
      return s->get_greater_equal(top, key, 0, &found, nullptr) && found == key;
   };
   CHECK(stored(1));
   CHECK(!stored(2));
   CHECK(stored(3));
}

TEST_CASE("the signed state checksum has the roots of the events databases when one has a row",
          "[storage][psitri][events]")
{
   const auto vectors = eventsRootVectors();
   REQUIRE(vectors.size() == 4);
   // the first is the database without a row
   REQUIRE(vectors[0].rows.empty());
   const auto emptyRoot = vectors[0].root;

   auto           path = directory("events-roots");
   SharedDatabase shared(path, config, psibase::storage::open_mode::create_new);
   auto           writer = shared.createWriter();
   auto           one    = revision(shared, writer, blockId(1), blockId(0), "block-1");

   // No row in any of the three: the member is not there, and the checksum
   // is the bytes it was before index requests (two roots, 65 bytes).
   const auto without = BuildStateChecksum{one, shared}();
   CHECK(!without.eventsRoots);
   CHECK(without.isCanonical());
   CHECK(psio::to_pssz(without).size() == 65);

   const DbId    events[] = {DbId::events1, DbId::events2, DbId::events3};
   std::uint32_t block    = 1;
   for (std::size_t filled = 0; filled < 3; ++filled)
      for (const auto& v : vectors)
      {
         if (v.rows.empty())
            continue;
         // the rows of the vector in one of the three, nothing in the others
         Database db(shared, one);
         auto     session = db.startWrite(writer);
         // (not in key order: the root is of the database, not of the writes)
         for (auto row = v.rows.rbegin(); row != v.rows.rend(); ++row)
            db.kvPutRaw(events[filled], row->first, row->second);
         auto state    = session.writeRevision(blockId(++block));
         auto checksum = BuildStateChecksum{state, shared}();
         REQUIRE(checksum.eventsRoots);
         CHECK(checksum.isCanonical());
         const Checksum256 roots[] = {checksum.eventsRoots->events1, checksum.eventsRoots->events2,
                                      checksum.eventsRoots->events3};
         for (std::size_t i = 0; i < 3; ++i)
            CHECK(roots[i] == (i == filled ? v.root : emptyRoot));
         // the two other roots are what they were
         CHECK(checksum.serviceRoot == without.serviceRoot);
         CHECK(checksum.nativeRoot == without.nativeRoot);
         CHECK(!checksum.headDelta);

         // A row removed again: the database has no row, and the member
         // goes with the last one
         Database after(shared, state);
         auto     removing = after.startWrite(writer);
         for (const auto& row : v.rows)
            after.kvRemoveRaw(events[filled], row.first);
         CHECK(!BuildStateChecksum{removing.writeRevision(blockId(++block)), shared}().eventsRoots);
      }
   // writeOnly (index thread 0) is not state: a row there changes nothing
   Database db(shared, one);
   auto     session = db.startWrite(writer);
   put(db, DbId::writeOnly, "event");
   CHECK(BuildStateChecksum{session.writeRevision(blockId(++block)), shared}() == without);
}
