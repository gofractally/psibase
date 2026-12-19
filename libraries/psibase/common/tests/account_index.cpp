#include <catch2/catch_all.hpp>
#include <psibase/AccountNumber.hpp>
#include <services/system/AccountIndex.hpp>

#include <algorithm>
#include <cstring>
#include <vector>

using namespace SystemService;

TEST_CASE("account index prefix bounds include exactly the requested names")
{
   using namespace AccountIndex;
   // Compare unsigned bytes as the database does.
   auto less = [](const auto& a, const auto& b)
   {
      auto order = std::memcmp(a.data(), b.data(), std::min(a.size(), b.size()));
      return order < 0 || (!order && a.size() < b.size());
   };
   std::vector<std::string> bases{
       "0", "1", "a", "a-0", "a-z", "a0", "a00", "a000", "aa", "ab", "abc",
       "abc-1", "abc1", "abcd", "abcdefghijk", "abcdefghijk0123456789xyz",
       "alice", "b", "bob", "x-admin", "z", "zz", "zzz", "zzzzzzzzzzzzzzzzzzzzzzzz"};
   auto malformed = key("a");
   malformed.back() += 1;  // Nonzero digit after padding
   CHECK(decode(malformed).first.empty());
   CHECK(decode(key("a--b")).first.empty());
   CHECK(decode(key(std::string(25, 'a'))).first.empty());
   std::vector<char> prev;
   for (const auto& name : bases)
   {
      for (auto sub : {0, 1, 9, 10, 255})
      {
         auto k = key(name, sub);
         CAPTURE(name, sub);
         REQUIRE(k.size() == 2 * ((name.size() + 2) / 3 + (sub != 0)));
         REQUIRE((decode(k) == std::pair{name, std::uint8_t(sub)}));
         if (!prev.empty())
            REQUIRE(less(prev, k));
         prev = k;
         for (const auto& other : bases)
            for (std::size_t n = 1; n <= other.size(); ++n)
            {
               auto prefix = std::string_view{other}.substr(0, n);
               bool inRange = !less(k, key(prefix)) && less(k, upper(prefix));
               REQUIRE(inRange == name.starts_with(prefix));
            }
      }
   }
}
