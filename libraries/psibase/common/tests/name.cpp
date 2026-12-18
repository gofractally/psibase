#include <catch2/catch_all.hpp>
#include <psibase/AccountNumber.hpp>
#include <psibase/MethodNumber.hpp>

#include <rapidjson/document.h>

#include <array>
#include <charconv>
#include <cstdint>
#include <fstream>
#include <iterator>
#include <string>
#include <string_view>
#include <system_error>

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
   static_assert("0ff1ciai"_a.value == 0xfd27333ab124ec00ull);  // 56 bits
   static_assert("abcdefghijklmnopqrstuvwx"_a.value == 0xec95e34669983b00ull);
   static_assert("abcdefghijklmnopqrstuvwx+255"_a == "#ozfpdizuzqoya+255"_a);
   CHECK("abcdefghijklmnopqrstuvwx+255"_a.str() == "#ozfpdizuzqoya+255");
   CHECK(AccountNumber{UINT64_MAX}.str() == "#p7777777777ya+255");
   CHECK(AccountNumber{"#iaaaaaaaaaaaa"}.value == 0x8000000000000000ull);

   // XXH64, seed 0, against the reference implementation's values. The last is
   // longer than 32 bytes: the four-lane part, which no account name reaches.
   static_assert(psibase::detail::accountHash("") == 0xef46db3751d8e999ull);
   static_assert(psibase::detail::accountHash("a") == 0xd24ec4f1a98c6e5bull);
   static_assert(psibase::detail::accountHash("abc") == 0x44bc2cf5ad770999ull);
   static_assert(psibase::detail::accountHash("Nobody inspects the spammish repetition") ==
                 0xfbcea83c8a378bf1ull);

   std::string s;
   for (unsigned n = 1; n <= 24; ++n)
   {
      s.push_back(static_cast<char>('a' + n - 1));
      auto id = AccountNumber{s};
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

// doc/consensus/vectors/account-names.json: the names, numbers and texts
// that the Rust coder writes (rust/psibase_names, test
// the_shared_vector_file_is_what_this_coder_gives) and the browser coder
// reads. A row where this coder gives something else is an account that the
// C++ node and the Rust node number differently.
namespace
{
   rapidjson::Document loadAccountNameVectors()
   {
      std::ifstream in{PSIBASE_ACCOUNT_NAME_VECTORS, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }

   // A string of the file as it is, with a NUL if it holds one
   std::string_view textOf(const rapidjson::Value& v)
   {
      REQUIRE(v.IsString());
      return {v.GetString(), v.GetStringLength()};
   }

   // A number of the file: a decimal string, the whole of it a u64
   std::uint64_t numberOf(const rapidjson::Value& row)
   {
      REQUIRE(row.IsObject());
      REQUIRE(row.HasMember("number"));
      auto          text  = textOf(row["number"]);
      std::uint64_t value = 0;
      auto [end, ec]      = std::from_chars(text.data(), text.data() + text.size(), value);
      REQUIRE(ec == std::errc{});
      REQUIRE(end == text.data() + text.size());
      return value;
   }

   // A text for a failure's message: what is not a printable ASCII
   // character is written as \xNN
   std::string shown(std::string_view text)
   {
      static constexpr char digits[] = "0123456789abcdef";
      std::string           result{'"'};
      for (unsigned char c : text)
      {
         if (c >= 0x20 && c < 0x7f && c != '"' && c != '\\')
            result += static_cast<char>(c);
         else
         {
            result += "\\x";
            result += digits[c >> 4];
            result += digits[c & 15];
         }
      }
      result += '"';
      return result;
   }
}  // namespace

TEST_CASE("the shared account name vectors are what this coder gives")
{
   // (A text that is no account's is 0 for the compiler as well: it is not
   // a compile error.)
   static_assert(AccountNumber{"Alice"}.value == 0);
   static_assert(AccountNumber{"a+0"}.value == 0);

   const auto doc = loadAccountNameVectors();
   REQUIRE(doc.IsObject());
   REQUIRE(doc.HasMember("version"));
   REQUIRE(doc["version"].GetInt() == 1);

   // names: reading `name` gives `number`; writing `number` gives `text`;
   // reading `text` gives `number`. A hashed name has bit 63 set, and its
   // text is not the name: the spelling is not in the number.
   REQUIRE(doc.HasMember("names"));
   const auto& names = doc["names"];
   REQUIRE(names.IsArray());
   REQUIRE(names.Size() > 0);
   for (const auto& row : names.GetArray())
   {
      const auto number = numberOf(row);
      const auto name   = textOf(row["name"]);
      const auto text   = textOf(row["text"]);
      REQUIRE(row["hashed"].IsBool());
      const bool hashed = row["hashed"].GetBool();
      INFO("names: " << shown(name) << " number " << number << " text " << shown(text)
                     << (hashed ? " hashed" : ""));
      CHECK(AccountNumber{name}.value == number);
      CHECK(AccountNumber{number}.str() == text);
      CHECK(AccountNumber{text}.value == number);
      CHECK(AccountNumber{number}.isHashed() == hashed);
      CHECK(((number >> 63) != 0) == hashed);
      CHECK((text == name) == !hashed);
      CHECK(isAccountNumberText(name));
      CHECK(isAccountNumberText(text));
   }

   // numbers: writing `number` gives `text` and reading `text` gives
   // `number`, also for a number that is no name's code.
   REQUIRE(doc.HasMember("numbers"));
   const auto& numbers = doc["numbers"];
   REQUIRE(numbers.IsArray());
   REQUIRE(numbers.Size() > 0);
   for (const auto& row : numbers.GetArray())
   {
      const auto number = numberOf(row);
      const auto text   = textOf(row["text"]);
      INFO("numbers: " << number << " text " << shown(text));
      CHECK(number != 0);
      CHECK(AccountNumber{number}.str() == text);
      CHECK(AccountNumber{text}.value == number);
      CHECK(isAccountNumberText(text));
   }

   // refused: reading gives 0, no account.
   REQUIRE(doc.HasMember("refused"));
   const auto& refused = doc["refused"];
   REQUIRE(refused.IsArray());
   REQUIRE(refused.Size() > 0);
   for (const auto& entry : refused.GetArray())
   {
      const auto text = textOf(entry);
      INFO("refused: " << shown(text));
      CHECK(!text.empty());
      CHECK(AccountNumber{text}.value == 0);
      CHECK_FALSE(isAccountNumberText(text));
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
   REQUIRE(fallback.str() == "#kujdx34aymc3w");
   REQUIRE(MethodNumber{fallback.str()} == fallback);
   REQUIRE(MethodNumber{0}.str().empty());
}
