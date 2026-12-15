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
                     "#0000000000000000",
                     "#8000000000000001",
                     "#FFFFFFFFFFFFFF00",
                     "#fffffffffffffg00",
                     "#800000000000000",
                     "#80000000000000000",
                     "#8000000000000000+01"})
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
   for (auto [id, text] : {Malformed{1, "#0000000000000000+1"},
                           Malformed{256, "#0000000000000100"},
                           Malformed{0x09178f0000000107ull, "#09178f0000000100+7"},
                           Malformed{(std::uint64_t{1} << 63) - 1, "#7fffffffffffff00+255"}})
   {
      INFO(text);
      CHECK(AccountNumber{id}.str() == text);
      CHECK(isAccountNumberText(text));
      CHECK(AccountNumber(text).value == id);
   }
   static_assert(AccountNumber("#09178f0000000100+7").value == 0x09178f0000000107ull);
   for (auto text : {"#09178f0000000000", "#09178f0000000000+7", "#0300000000000000"})
   {
      INFO(text);
      CHECK_FALSE(isAccountNumberText(text));
      CHECK(AccountNumber(text).value == 0);
   }
   CHECK_FALSE(isAccountNumberText(std::string_view("alice\0", 6)));
   CHECK_FALSE(isAccountName("alice+1"));
   CHECK_FALSE(isAccountName("#8000000000000000"));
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
   CHECK(AccountNumber{"alice"_a.value | 0x100}.str() == "#09178f0000000100");
   CHECK(AccountNumber{255}.str() == "#0000000000000000+255");
}

TEST_CASE("account hash fallback round trips as tagged hex")
{
   static_assert("0ff1ciai"_a.value == 0xb196094bd0f1eb00ull);  // 56 bits
   static_assert("abcdefghijklmnopqrstuvwx"_a.value == 0x866c01c5bde3a700ull);
   static_assert("abcdefghijklmnopqrstuvwx+255"_a == "#866c01c5bde3a700+255"_a);
   CHECK("abcdefghijklmnopqrstuvwx+255"_a.str() == "#866c01c5bde3a700+255");
   CHECK(AccountNumber{UINT64_MAX}.str() == "#ffffffffffffff00+255");
   CHECK(AccountNumber{"#8000000000000000"}.value == 0x8000000000000000ull);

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
   CHECK(packAccountName("#8000000000000000") == 0);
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

TEST_CASE("valid-method-names-check")
{
   REQUIRE(psibase::MethodNumber("a").value == 32783);
   REQUIRE(psibase::MethodNumber("b").value == 196);
   REQUIRE(psibase::MethodNumber("c").value == 32884);
   REQUIRE(psibase::MethodNumber("abc123").value == 691485674271);
   REQUIRE(psibase::MethodNumber("spiderman").value == 311625498215);
   REQUIRE(psibase::MethodNumber("brucewayne").value == 56488722015273161);
   REQUIRE(psibase::MethodNumber("anthonystark").value == 50913722085663764);
   REQUIRE(psibase::MethodNumber("natasharomanoff").value == 6905860632893337981);
   REQUIRE(psibase::MethodNumber("NATASHAROMANOFF").value == 679355919866582572);
   REQUIRE(psibase::MethodNumber("abcdefghijklmnopqrstuvwxyz").value == 2393445670689189432);
}

TEST_CASE("convert-method-names-back-to-string")
{
   REQUIRE(psibase::MethodNumber(32783).str() == "a");
   REQUIRE(psibase::MethodNumber(196).str() == "b");
   REQUIRE(psibase::MethodNumber(32884).str() == "c");
   REQUIRE(psibase::MethodNumber(311625498215).str() == "spiderman");
   REQUIRE(psibase::MethodNumber(56488722015273161).str() == "brucewayne");
   REQUIRE(psibase::MethodNumber(50913722085663764).str() == "anthonystark");
   REQUIRE(psibase::MethodNumber(6905860632893337981).str() == "#psaoryoiluhlrpyn");
   REQUIRE(psibase::MethodNumber(0).str() == "");
}
