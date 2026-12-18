#include <catch2/catch_all.hpp>
#include <psibase/AccountNumber.hpp>
#include <psibase/MethodNumber.hpp>

#include <array>
#include <string_view>

using namespace psibase;

TEST_CASE("account text is canonical")
{
   CHECK(AccountNumber("").value == 0);
   CHECK(AccountNumber{}.str().empty());
   CHECK(isAccountNumberText(""));
   CHECK_FALSE(isAccountName(""));
   for (auto name : {"?",
                     "what?",
                     "?what",
                     "Alice",
                     "al_ice",
                     "a b",
                     "-foo",
                     "foo-",
                     "a--b",
                     "abcdefghijklmnopqrstuvwxy",
                     "+1",
                     "alice+",
                     "alice+0",
                     "alice+01",
                     "a+1+2",
                     "a+-1",
                     "a+256",
                     "a+999999999999999",
                     "#",
                     "#aaaaaaaaaaaaa",
                     "#iaaaaaaaaaaab",
                     "#P7777777777YA",     // upper case
                     "#p7777777777y1",     // 1 is not in the alphabet
                     "#q7777777777ya",     // more than 64 bits
                     "#iaaaaaaaaaaa",      // 12 characters
                     "#iaaaaaaaaaaaaa",    // 14 characters
                     "#8000000000000000",  // the hex form is not read
                     "#iaaaaaaaaaaaa+01"})
   {
      INFO(name);
      CHECK_FALSE(isAccountNumberText(name));
      CHECK(AccountNumber(name).value == 0);
   }
   // An arithmetic code that is no spelling's has the hex form: an ID off
   // the wire is never shown as nothing and parses back. The hex form of an
   // ID that has a spelling is refused, so every ID has one text.
   struct Malformed
   {
      std::uint64_t id;
      const char*   text;
   };
   for (auto [id, text] : {Malformed{1, "#aaaaaaaaaaaaa+1"},
                           Malformed{256, "#aaaaaaaaaaaia"},
                           Malformed{0x09178f0000000107ull, "#asf4paaaaaaia+7"},
                           Malformed{(std::uint64_t{1} << 63) - 1, "#h7777777777ya+255"}})
   {
      INFO(text);
      CHECK(AccountNumber{id}.str() == text);
      CHECK(isAccountNumberText(text));
      CHECK(AccountNumber(text).value == id);
   }
   static_assert(AccountNumber("#asf4paaaaaaia+7").value == 0x09178f0000000107ull);
   for (auto text : {"#asf4paaaaaaaa", "#asf4paaaaaaaa+7", "#agaaaaaaaaaaa"})
   {
      INFO(text);
      CHECK_FALSE(isAccountNumberText(text));
      CHECK(AccountNumber(text).value == 0);
   }
   CHECK_FALSE(isAccountNumberText(std::string_view("alice\0", 6)));
   CHECK_FALSE(isAccountName("alice+1"));
   CHECK_FALSE(isAccountName("#iaaaaaaaaaaaa"));
   CHECK(AccountNumber::withSeparator("alice/7", "/") == "alice+7"_a);
   CHECK(AccountNumber::withSeparator("alice/07", "/").value == 0);
   CHECK(number_to_name("alice+7"_a.value, "/") == "alice/7");
}

TEST_CASE("account arithmetic codes match the pinned model")
{
   static_assert("alice"_a.value == 0x09178f0000000000ull);
   static_assert("ethrelay+255"_a.value == 0x0144fae1fa0000ffull);
   for (unsigned prev = 0; prev < 38; ++prev)
   {
      psibase::detail::AccountRowModel row(prev);
      unsigned                         sum = 0;
      for (unsigned symbol = 0; symbol < 38; ++symbol)
      {
         REQUIRE(row.start(symbol) == sum);
         sum += row.weight(symbol);
      }
      REQUIRE(row.total() == sum);
      REQUIRE(sum <= 32768);
   }

   struct Vector
   {
      const char*   name;
      std::uint64_t id;
   };
   for (auto [name, id] : std::array{
            Vector{"a", 0x0300000000000000ull},
            Vector{"b", 0x59c0000000000000ull},
            Vector{"c", 0x4a40000000000000ull},
            Vector{"abc123", 0x0c13948400000000ull},
            Vector{"spiderman", 0x2c998346a4000000ull},
            Vector{"brucewayne", 0x5cd9ac2365520000ull},
            Vector{"x-transact", 0x7e1db0b841498000ull},
            Vector{"auth-rcovr", 0x0b3c840331ff7600ull},
            Vector{"0ff1cla1", 0x7402337a06648500ull},  // exactly 55 bits
        })
   {
      INFO(name);
      CHECK(AccountNumber{name}.value == id);
      CHECK(AccountNumber{id}.str() == name);
      CHECK_FALSE(AccountNumber{id}.isHashed());
   }
   // Unused arithmetic bits must be zero: such an ID has no spelling, and
   // neither has a subaccount of the null account. Both are written in hex.
   CHECK(AccountNumber{"alice"_a.value | 0x100}.str() == "#asf4paaaaaaia");
   CHECK(AccountNumber{255}.str() == "#aaaaaaaaaaaaa+255");
}

TEST_CASE("account hash fallback round trips as tagged hex")
{
   static_assert("0ff1ciai"_a.value == 0xb196094bd0f1eb00ull);  // 56 bits
   static_assert("abcdefghijklmnopqrstuvwx"_a.value == 0x866c01c5bde3a700ull);
   static_assert("abcdefghijklmnopqrstuvwx+255"_a == "#im3abyw66hjya+255"_a);
   CHECK("abcdefghijklmnopqrstuvwx+255"_a.str() == "#im3abyw66hjya+255");
   CHECK(AccountNumber{UINT64_MAX}.str() == "#p7777777777ya+255");
   CHECK(AccountNumber{"#iaaaaaaaaaaaa"}.value == 0x8000000000000000ull);

   std::string s;
   for (unsigned n = 1; n <= 24; ++n)
   {
      s.push_back(static_cast<char>('a' + n - 1));
      auto id = AccountNumber{s};
      CHECK(psibase::detail::accountHash(s) == psio::detail::seahash(s));
      CHECK(AccountNumber{id.str()} == id);
   }
   for (auto base : {"ethrelay"_a, "abcdefghijklmnopqrstuvwx"_a})
   {
      for (unsigned sub = 0; sub <= 255; ++sub)
      {
         auto id = AccountNumber{base, static_cast<std::uint8_t>(sub)};
         REQUIRE(id.base() == base);
         REQUIRE(id.subaccount() == sub);
         REQUIRE(AccountNumber{id.str()} == id);
      }
   }
}

TEST_CASE("full base-38 names are lossless and reject malformed padding")
{
   constexpr auto max = packAccountName("zzzzzzzzzzzzzzzzzzzzzzzz");
   static_assert((max >> 126) == 0);
   static_assert(
       packAccountName("alice") ==
       (static_cast<unsigned __int128>(0x14888dbc45b31620ull) << 64 | 0x8f9182789da00000ull));
   CHECK(unpackAccountName(max) == "zzzzzzzzzzzzzzzzzzzzzzzz");
   CHECK(unpackAccountName(max + 1).empty());
   CHECK(unpackAccountName(packAccountName("alice") + 1).empty());
   CHECK(unpackAccountName(0).empty());
   CHECK(packAccountName("alice+1") == 0);
   CHECK(packAccountName("#iaaaaaaaaaaaa") == 0);
   for (auto name : {"a", "0", "a-0", "1234567890abcdefghijklmn", "abcdefghijklmnopqrstuvwx"})
   {
      CHECK(unpackAccountName(packAccountName(name)) == name);
   }
}

TEST_CASE("invalid-method-names-are-zeroed")
{
   auto acc = psibase::MethodNumber("");
   REQUIRE(acc.value == 0);

   acc = psibase::MethodNumber("?");
   REQUIRE(acc.value == 0);

   acc = psibase::MethodNumber("a?");
   REQUIRE(acc.value == 0);

   acc = psibase::MethodNumber("eaorintsl?");
   REQUIRE(acc.value == 0);
}

TEST_CASE("method names round trip through direct codes and canonical hash literals")
{
   using psibase::MethodNumber;
   static_assert(MethodNumber{"transfer"}.value == 0x77e0000000000000ull);
   static_assert(MethodNumber{"closeP2P"} != MethodNumber{"closepip"});
   static_assert(MethodNumber{"get_value"} != MethodNumber{"getqvalue"});
   for (std::string_view text : {"a", "b", "c", "abc123", "spiderman", "brucewayne",
                                 "anthonystark", "get_resources", "setmaxservicespertransaction",
                                 "setpublickeywithrecoverypartner"})
   {
      auto id = MethodNumber{text};
      REQUIRE(id.str() == text);
      REQUIRE(MethodNumber{id.str()} == id);
   }
   auto fallback = MethodNumber{"someVeryLongMethodNameThatHashes"};
   REQUIRE(fallback.str() == "#ndisaksuyntjs");
   REQUIRE(MethodNumber{fallback.str()} == fallback);
   REQUIRE(MethodNumber{0}.str().empty());
}
