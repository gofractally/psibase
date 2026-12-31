// psibase's leaf value types as PSIO defines them: PSSZ bytes, key bytes and
// order, I-JSON text in both directions, the schema IR, and rejection of
// invalid input. Runs natively and in a WASM guest.
#include <catch2/catch_all.hpp>

#include <psibase/AccountNumber.hpp>
#include <psibase/ContentId.hpp>
#include <psibase/MethodNumber.hpp>
#include <psibase/TokenName.hpp>
#include <psibase/TokenNumbers.hpp>
#include <psibase/crypto.hpp>
#include <psibase/schema.hpp>
#include <psibase/time.hpp>

#include <psio/json.hpp>
#include <psio/key.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_ir.hpp>
#include <psio/pssz_ir_json.hpp>
#include <psio/pssz_transcode.hpp>
#include <psio/schema_builder.hpp>

#include <algorithm>
#include <array>
#include <chrono>
#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <tuple>
#include <type_traits>
#include <vector>

using namespace psibase;
namespace st = psio::schema_types;
namespace ir = psio::pssz_ir;

namespace
{
   std::string hex(std::span<const char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       out;
      for (unsigned char c : bytes)
      {
         out += digits[c >> 4];
         out += digits[c & 15];
      }
      return out;
   }

   std::vector<char> unhex(std::string_view text)
   {
      auto nibble = [](char c) { return c <= '9' ? c - '0' : c - 'a' + 10; };
      std::vector<char> out;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         out.push_back(static_cast<char>(nibble(text[i]) << 4 | nibble(text[i + 1])));
      return out;
   }

   template <typename T>
   std::string pssz(const T& value)
   {
      std::vector<char> bytes;
      REQUIRE(psio::encode_pssz_checked(psio::pssz{}, value, bytes).ok());
      REQUIRE(psio::validate<T>(psio::pssz{}, std::span<const char>{bytes}).ok());
      CHECK(psio::decode<T>(psio::pssz{}, std::span<const char>{bytes}) == value);
      return hex(bytes);
   }

   template <typename T>
   bool psszValid(std::string_view bytes)
   {
      const auto raw = unhex(bytes);
      return psio::validate<T>(psio::pssz{}, std::span<const char>{raw}).ok();
   }

   template <typename T>
   std::string key(const T& value)
   {
      const auto bytes = psio::to_key(value);
      REQUIRE(psio::validate<T>(psio::key{}, std::span<const char>{bytes}).ok());
      CHECK(psio::decode<T>(psio::key{}, std::span<const char>{bytes}) == value);
      return hex(bytes);
   }

   template <typename T>
   bool keyValid(std::string_view bytes)
   {
      const auto raw = unhex(bytes);
      return psio::validate<T>(psio::key{}, std::span<const char>{raw}).ok();
   }

   // The values in ascending order must have ascending keys.
   template <typename T>
   void checkKeyOrder(std::vector<T> values)
   {
      std::sort(values.begin(), values.end());
      for (std::size_t i = 0; i + 1 < values.size(); ++i)
      {
         const auto a = psio::to_key(values[i]);
         const auto b = psio::to_key(values[i + 1]);
         INFO(hex(a) << " < " << hex(b));
         CHECK((values[i] < values[i + 1]) ==
               std::lexicographical_compare(
                   a.begin(), a.end(), b.begin(), b.end(),
                   [](char x, char y) { return static_cast<unsigned char>(x) < static_cast<unsigned char>(y); }));
      }
   }

   template <typename T>
   std::string ijson(const T& value)
   {
      std::string text;
      REQUIRE(psio::encode_json_checked(psio::ijson{}, value, text).ok());
      T back{};
      REQUIRE(psio::decode_json_checked(psio::ijson{}, std::span<const char>{text}, back).ok());
      CHECK(back == value);
      return text;
   }

   template <typename T>
   std::optional<T> fromIjson(std::string_view text)
   {
      T value{};
      if (!psio::decode_json_checked(psio::ijson{}, std::span<const char>{text}, value).ok())
         return std::nullopt;
      // `validate` and `decode` agree on what is accepted.
      CHECK(psio::validate_json<T>(psio::ijson{}, std::span<const char>{text}).ok());
      return value;
   }

   template <typename T>
   bool ijsonRejected(std::string_view text)
   {
      T value{};
      return !psio::validate_json<T>(psio::ijson{}, std::span<const char>{text}).ok() &&
             !psio::decode_json_checked(psio::ijson{}, std::span<const char>{text}, value).ok();
   }

   // Every leaf type as a member, so that the schema and the schema-driven
   // codecs see each one in place.
   struct Leaves
   {
      AccountNumber account;
      MethodNumber  method;
      TimePointSec  sec;
      TimePointUSec usec;
      Seconds       seconds;
      MicroSeconds  micros;
      Checksum160   hash160;
      Checksum256   hash256;
      Checksum512   hash512;
      friend bool   operator==(const Leaves&, const Leaves&) = default;
   };
   PSIO_REFLECT(Leaves, account, method, sec, usec, seconds, micros, hash160, hash256, hash512)

   const st::AnyType& memberType(const st::Schema& schema, std::string_view name)
   {
      const st::AnyType root{st::Type{"Leaves"}};
      const auto&       object = std::get<st::Object>(root.resolve(schema)->value);
      for (const auto& member : object.members)
         if (member.name == name)
            return *member.type->resolve(schema);
      FAIL("no member " << name);
      return *root.resolve(schema);
   }

   template <std::size_t N>
   std::array<std::uint8_t, N> digest()
   {
      std::array<std::uint8_t, N> out;
      for (std::size_t i = 0; i < N; ++i)
         out[i] = static_cast<std::uint8_t>(0xf0 + i * 7);
      return out;
   }
}  // namespace

// ── AccountNumber ───────────────────────────────────────────────────────────

TEST_CASE("AccountNumber: PSSZ is the 64-bit value, little-endian")
{
   static_assert(psio::Reflected<AccountNumber>);
   static_assert(psio::is_dwnc_v<AccountNumber>);
   CHECK(pssz(AccountNumber{"alice"}) == "00000000008f1709");
   CHECK(pssz(AccountNumber{}) == "0000000000000000");
   CHECK(pssz(AccountNumber{AccountNumber{"alice"}, 7}) == "07000000008f1709");
   CHECK(pssz(AccountNumber{0x0102030405060708}) == "0807060504030201");
   CHECK(psio::size_of(psio::pssz{}, AccountNumber{"alice"}) == 8);

   CHECK(psszValid<AccountNumber>("00000000008f1709"));
   CHECK_FALSE(psszValid<AccountNumber>(""));
   CHECK_FALSE(psszValid<AccountNumber>("00000000008f17"));
   CHECK_FALSE(psszValid<AccountNumber>("00000000008f170900"));
}

TEST_CASE("AccountNumber: key is the value, big-endian, and sorts like it")
{
   CHECK(key(AccountNumber{"alice"}) == "09178f0000000000");
   CHECK(key(AccountNumber{}) == "0000000000000000");
   CHECK(key(AccountNumber{0x0102030405060708}) == "0102030405060708");
   CHECK_FALSE(keyValid<AccountNumber>("09178f00000000"));
   CHECK_FALSE(keyValid<AccountNumber>("09178f000000000000"));

   std::vector<AccountNumber> accounts;
   for (auto name : {"", "a", "alice", "alicf", "bob", "a-b-c", "0", "zzzzzzzzzz", "z", "transact",
                     "accounts", "alice2"})
      accounts.push_back(AccountNumber{name});
   accounts.push_back(AccountNumber{AccountNumber{"alice"}, 1});
   accounts.push_back(AccountNumber{AccountNumber{"alice"}, 255});
   accounts.push_back(AccountNumber{~std::uint64_t{0}});
   accounts.push_back(AccountNumber{0x8000000000000000ull});
   checkKeyOrder(accounts);

   // A composite key starts with the account's own key.
   const auto composite = psio::to_key(std::tuple{AccountNumber{"alice"}, std::uint32_t{7}});
   CHECK(hex(composite) == "09178f000000000000000007");
   CHECK(hex(psio::key_prefix<std::tuple<AccountNumber, std::uint32_t>>(AccountNumber{"alice"})) ==
         "09178f0000000000");
}

TEST_CASE("AccountNumber: I-JSON is the name")
{
   CHECK(ijson(AccountNumber{"alice"}) == R"("alice")");
   CHECK(ijson(AccountNumber{}) == R"("")");
   CHECK(ijson(AccountNumber{"abcdefghijk"}) == R"("#m4jluihhxryaa")");
   CHECK(fromIjson<AccountNumber>(R"("abcdefghijk+255")") == AccountNumber{"#m4jluihhxryaa+255"});
   CHECK(ijson(AccountNumber{"a-b-c"}) == R"("a-b-c")");
   CHECK(ijson(AccountNumber{"0"}) == R"("0")");
   CHECK(ijson(AccountNumber{"zzzzzzzzzz"}) == R"("zzzzzzzzzz")");
   CHECK(ijson(AccountNumber{AccountNumber{"alice"}, 7}) == R"("alice+7")");
   CHECK(ijson(AccountNumber{AccountNumber{"alice"}, 255}) == R"("alice+255")");
   CHECK(fromIjson<AccountNumber>(R"(  "alice"  )") == AccountNumber{"alice"});
   CHECK(fromIjson<AccountNumber>(R"("alice+7")")->subaccount() == 7);
}

TEST_CASE("AccountNumber: text that is not exactly an account's name is rejected")
{
   for (auto text : {
            R"("Alice")",        // upper case
            R"("-alice")",       // leading separator
            R"("alice-")",       // trailing separator
            R"("a--b")",         // doubled separator
            R"("abcdefghijklmnopqrstuvwxy")",  // 25 characters
            R"("#iaaaaaaaaaaab")", // subaccount bits in the base
            R"("#asf4paaaaaaaa")", // the hex of an ID that has a spelling
            R"("al ice")",       // outside the alphabet
            R"("al_ice")",
            R"("alice+0")",      // subaccount 0 is the account itself
            R"("alice+07")",     // not the canonical subaccount
            R"("alice+256")",    // subaccount out of range
            R"("alice+")",
            R"("alice")",   // escapes are text, and this text is fine
        })
   {
      INFO(text);
      if (std::string_view{text} == R"("alice")")
         CHECK(fromIjson<AccountNumber>(text) == AccountNumber{"alice"});
      else
         CHECK(ijsonRejected<AccountNumber>(text));
   }
   // Not a string at all.
   for (auto text : {"5", "null", "true", R"({"value":5})", R"(["alice"])", R"("alice" x)", ""})
   {
      INFO(text);
      CHECK(ijsonRejected<AccountNumber>(text));
   }
   // The adapter itself: validate is what the JSON reader applies.
   auto valid = [](std::string_view text)
   { return AccountNumberText::validate(std::span<const char>{text}).ok(); };
   CHECK(valid("alice"));
   CHECK(valid(""));
   CHECK_FALSE(valid("Alice"));
   CHECK_FALSE(valid("alice\n"));
   CHECK_FALSE(valid(std::string_view{"ali\0ce", 6}));
}

// ── MethodNumber ────────────────────────────────────────────────────────────

TEST_CASE("MethodNumber: PSSZ is the 64-bit value, little-endian")
{
   static_assert(psio::Reflected<MethodNumber>);
   static_assert(psio::is_dwnc_v<MethodNumber>);
   CHECK(pssz(MethodNumber{"transfer"}) == "000000000000e077");
   CHECK(pssz(MethodNumber{}) == "0000000000000000");
   CHECK(pssz(MethodNumber{"someVeryLongMethodNameThatHashes"}) == "760b8601df7724aa");
   CHECK(psio::size_of(psio::pssz{}, MethodNumber{"transfer"}) == 8);
   CHECK_FALSE(psszValid<MethodNumber>("41b6aa42ce0000"));
   CHECK_FALSE(psszValid<MethodNumber>("000000000000e07700"));
}

TEST_CASE("MethodNumber: key is the value, big-endian, and sorts like it")
{
   CHECK(key(MethodNumber{"transfer"}) == "77e0000000000000");
   CHECK(key(MethodNumber{}) == "0000000000000000");
   CHECK_FALSE(keyValid<MethodNumber>("000000ce42aab6"));

   std::vector<MethodNumber> methods;
   for (auto name : {"", "transfer", "setcode", "init", "credit", "debit", "a", "z",
                     "someVeryLongMethodNameThatHashes", "startsession"})
      methods.push_back(MethodNumber{name});
   methods.push_back(MethodNumber{~std::uint64_t{0}});
   checkKeyOrder(methods);

   // (service, method): the key of a pair is the two keys in order.
   CHECK(hex(psio::to_key(std::tuple{AccountNumber{"alice"}, MethodNumber{"transfer"}})) ==
         "09178f000000000077e0000000000000");
}

TEST_CASE("MethodNumber: I-JSON is the name")
{
   CHECK(ijson(MethodNumber{"transfer"}) == R"("transfer")");
   CHECK(ijson(MethodNumber{}) == R"("")");
   CHECK(ijson(MethodNumber{"setcode"}) == R"("setcode")");
   // A name that does not compress is written as its hash...
   CHECK(ijson(MethodNumber{"someVeryLongMethodNameThatHashes"}) == R"("#kujdx34aymc3w")");
   // ...and read from either spelling.
   CHECK(fromIjson<MethodNumber>(R"("someVeryLongMethodNameThatHashes")") ==
         MethodNumber{"someVeryLongMethodNameThatHashes"});
   CHECK(fromIjson<MethodNumber>(R"("#kujdx34aymc3w")") ==
         MethodNumber{"someVeryLongMethodNameThatHashes"});
   // An identifier as written in source names the same method.
   CHECK(fromIjson<MethodNumber>(R"("setCode")") == MethodNumber{"setcode"});
   CHECK(fromIjson<MethodNumber>(R"("setCode")") == MethodNumber{"setCode"});
}

TEST_CASE("MethodNumber: text that names no method is rejected")
{
   for (auto text : {
            R"("bad name")",           // outside the alphabet
            R"("a-b")",
            R"("tränsfer")",
            R"("#abc")",               // a hash form is '#' and 16 lowercase hex digits
            R"("#zzzzzzzzzzzzzzzz")",  // letters outside the hash alphabet
            R"("#7000000000000000")",  // not the hash form of a hashed name
            R"("#")",
            "7",
            "null",
            R"({"value":7})",
            R"("transfer" "x")",
        })
   {
      INFO(text);
      CHECK(ijsonRejected<MethodNumber>(text));
   }
}

// ── Time ────────────────────────────────────────────────────────────────────

namespace
{
   using namespace std::chrono;
   constexpr TimePointSec  instant{Seconds{1795342530}};  // 2026-11-22T10:15:30Z
   constexpr TimePointUSec instantUSec{MicroSeconds{1795342530123456}};
}  // namespace

TEST_CASE("Time: PSSZ and key are the tick count")
{
   static_assert(instant == TimePointSec{duration_cast<Seconds>(
                                sys_days{2026y / 11 / 22}.time_since_epoch() + 10h + 15min + 30s)});
   CHECK(pssz(instant) == "c2c0026b00000000");
   CHECK(pssz(TimePointSec{Seconds{-1}}) == "ffffffffffffffff");
   CHECK(pssz(instantUSec) == "c016c2c1da600600");
   CHECK(pssz(Seconds{5}) == "0500000000000000");
   CHECK(pssz(Seconds{-5}) == "fbffffffffffffff");
   CHECK(pssz(MicroSeconds{1500000}) == "60e3160000000000");
   CHECK_FALSE(psszValid<TimePointSec>("c2c0026b000000"));
   CHECK_FALSE(psszValid<MicroSeconds>("60e316000000000000"));

   // Sign-flipped big-endian: byte order is chronological order.
   CHECK(key(instant) == "800000006b02c0c2");
   CHECK(key(TimePointSec{Seconds{-1}}) == "7fffffffffffffff");
   CHECK(key(instantUSec) == "800660dac1c216c0");
   CHECK(key(Seconds{5}) == "8000000000000005");
   CHECK(key(Seconds{-5}) == "7ffffffffffffffb");
   CHECK_FALSE(keyValid<TimePointSec>("800000006b02c0"));

   checkKeyOrder(std::vector<TimePointSec>{TimePointSec::min(), TimePointSec{Seconds{-1}},
                                           TimePointSec{}, TimePointSec{Seconds{1}}, instant,
                                           TimePointSec{Seconds{1795342531}}, TimePointSec::max()});
   checkKeyOrder(std::vector<TimePointUSec>{TimePointUSec::min(), TimePointUSec{MicroSeconds{-1}},
                                            TimePointUSec{}, instantUSec, TimePointUSec::max()});
   checkKeyOrder(std::vector<Seconds>{Seconds::min(), Seconds{-5}, Seconds{0}, Seconds{5},
                                      Seconds::max()});
   checkKeyOrder(std::vector<MicroSeconds>{MicroSeconds::min(), MicroSeconds{-1}, MicroSeconds{0},
                                           MicroSeconds{1}, MicroSeconds::max()});
}

TEST_CASE("Time: a time point is RFC 3339 text, a duration its tick count")
{
   CHECK(ijson(instant) == R"("2026-11-22T10:15:30Z")");
   CHECK(ijson(TimePointSec{}) == R"("1970-01-01T00:00:00Z")");
   CHECK(ijson(TimePointSec{Seconds{-1}}) == R"("1969-12-31T23:59:59Z")");
   CHECK(ijson(instantUSec) == R"("2026-11-22T10:15:30.123456Z")");
   CHECK(ijson(TimePointUSec{MicroSeconds{1}}) == R"("1970-01-01T00:00:00.000001Z")");

   CHECK(ijson(Seconds{5}) == "5");
   CHECK(ijson(Seconds{-5}) == "-5");
   CHECK(ijson(MicroSeconds{1500000}) == "1500000");
   // A 64-bit count beyond 2^53 - 1 is a string under I-JSON.
   CHECK(ijson(MicroSeconds{9007199254740993}) == R"("9007199254740993")");

   // Any RFC 3339 date-time is read; the offset is applied.
   CHECK(fromIjson<TimePointSec>(R"("2026-11-22t10:15:30z")") == instant);
   CHECK(fromIjson<TimePointSec>(R"("2026-11-22T12:15:30+02:00")") == instant);
   CHECK(fromIjson<TimePointSec>(R"("2026-11-22T10:15:30.000Z")") == instant);
   CHECK(fromIjson<TimePointUSec>(R"("2026-11-22T10:15:30.1234560Z")") == instantUSec);
   CHECK(fromIjson<TimePointUSec>(R"("2026-11-22T10:15:30Z")") ==
         TimePointUSec{MicroSeconds{1795342530000000}});
   CHECK(fromIjson<MicroSeconds>(R"("5")") == MicroSeconds{5});
}

// A block's time (TimePointSec32; BlockTime of block.hpp is this type,
// gofractally/psibase#2581):
// whole seconds since 1970 in 32 unsigned bits. Its bytes are the count, its
// text has no fraction, and PSIO's reader takes nothing the 32 bits cannot
// hold exactly: no part of a second, no time before 1970 or after 2106.
TEST_CASE("Time: a block's time is whole seconds in 32 unsigned bits")
{
   static_assert(std::is_same_v<TimePointSec32::rep, std::uint32_t>);
   static_assert(std::is_same_v<TimePointSec32::duration::period, std::ratio<1>>);
   constexpr TimePointSec32 newYear{seconds32(1767225600)};  // 2026-01-01T00:00:00Z
   constexpr TimePointSec32 last{seconds32(0xffff'ffffu)};   // 2106-02-07T06:28:15Z
   static_assert(TimePointSec{newYear} ==
                 TimePointSec{duration_cast<Seconds>(sys_days{2026y / 1 / 1}.time_since_epoch())});
   static_assert(secondsOf(last) == 4294967295);

   // Packed: the count, 4 bytes
   CHECK(pssz(newYear) == "00b95569");
   CHECK(pssz(TimePointSec32{}) == "00000000");
   CHECK(pssz(last) == "ffffffff");
   CHECK_FALSE(psszValid<TimePointSec32>("00b9556900000000"));  // the 8 bytes of a 64-bit count
   CHECK_FALSE(psszValid<TimePointSec32>("00b955"));
   // Key: big-endian, and no sign to flip
   CHECK(key(newYear) == "6955b900");
   CHECK(key(TimePointSec32{}) == "00000000");
   CHECK(key(last) == "ffffffff");
   checkKeyOrder(
       std::vector<TimePointSec32>{TimePointSec32{}, TimePointSec32{seconds32(1)}, newYear, last});

   // Text: RFC 3339 with no fraction
   CHECK(ijson(newYear) == R"("2026-01-01T00:00:00Z")");
   CHECK(ijson(TimePointSec32{}) == R"("1970-01-01T00:00:00Z")");
   CHECK(ijson(last) == R"("2106-02-07T06:28:15Z")");
   CHECK(psio::time_schema_id<TimePointSec32>() == "time-point-seconds");

   // A reader takes a fraction that is all zeros, and an offset
   CHECK(fromIjson<TimePointSec32>(R"("2026-01-01T00:00:00Z")") == newYear);
   CHECK(fromIjson<TimePointSec32>(R"("2026-01-01T00:00:00.000000Z")") == newYear);
   CHECK(fromIjson<TimePointSec32>(R"("2026-01-01T00:00:00.0Z")") == newYear);
   CHECK(fromIjson<TimePointSec32>(R"("2026-01-01T02:00:00+02:00")") == newYear);
   CHECK(fromIjson<TimePointSec32>(R"("1970-01-01T00:00:00Z")") == TimePointSec32{});
   CHECK(fromIjson<TimePointSec32>(R"("2106-02-07T06:28:15Z")") == last);
   // It refuses any other fraction (nothing is rounded), and a time the 32
   // bits cannot hold (nothing wraps)
   for (auto text : {
            R"("2026-01-01T00:00:00.000001Z")",
            R"("2026-01-01T00:00:00.5Z")",
            R"("2026-01-01T00:00:00.999999Z")",
            R"("1969-12-31T23:59:59Z")",  // one second before the first
            R"("2106-02-07T06:28:16Z")",  // one second after the last
            R"("2242-03-16T12:56:32Z")",  // 2^33 seconds: wrapped it would be 1970
            R"("9999-12-31T23:59:59Z")",
            R"("1970-01-01T00:00:00+00:01")",  // a minute before the first
            "1767225600",                      // a number is not a time
            "null",
        })
   {
      INFO(text);
      CHECK(ijsonRejected<TimePointSec32>(text));
   }
   // PSIO's own words for the two refusals, and the value is left alone
   TimePointSec32 out{seconds32(7)};
   CHECK(std::string_view{psio::parse_time_text("2026-01-01T00:00:00.5Z", out)} ==
         "time: fraction is finer than the unit");
   CHECK(std::string_view{psio::parse_time_text("2106-02-07T06:28:16Z", out)} ==
         "time: outside the range of the tick type");
   CHECK(std::string_view{psio::parse_time_text("1969-12-31T23:59:59Z", out)} ==
         "time: outside the range of the tick type");
   CHECK(out == TimePointSec32{seconds32(7)});
   CHECK(psio::parse_time_text("2026-01-01T00:00:00.000000Z", out) == nullptr);
   CHECK(out == newYear);
}

TEST_CASE("Time: text that is not exactly representable is rejected")
{
   for (auto text : {
            R"("2026-11-22T10:15:30.5Z")",   // finer than seconds: never rounded
            R"("2026-11-22T10:15:60Z")",     // leap second
            R"("2026-11-22T10:15:30")",      // no offset
            R"("2026-11-22 10:15:30Z")",     // space instead of T
            R"("2026-02-30T10:15:30Z")",     // no such day
            R"("2026-13-01T00:00:00Z")",
            R"("2026-11-22T24:00:00Z")",
            R"("10000-01-01T00:00:00Z")",
            "1795342530",                    // a number is not a time point
            "null",
        })
   {
      INFO(text);
      CHECK(ijsonRejected<TimePointSec>(text));
   }
   CHECK(ijsonRejected<TimePointUSec>(R"("2026-11-22T10:15:30.1234567Z")"));
   CHECK(ijsonRejected<TimePointUSec>("1795342530123456"));
   for (auto text : {"1.5", R"("abc")", R"("1.5")", "9007199254740993", "null",
                     R"("2026-11-22T10:15:30Z")"})
   {
      INFO(text);
      CHECK(ijsonRejected<MicroSeconds>(text));
   }
   // A time point outside years 0000..9999 has no text; its bytes are fine.
   std::string out;
   CHECK_FALSE(psio::encode_json_checked(psio::ijson{}, TimePointSec::max(), out).ok());
   CHECK(pssz(TimePointSec::max()) == "ffffffffffffff7f");
}

// ── Digests ─────────────────────────────────────────────────────────────────

TEST_CASE("Digests: PSSZ and key are the bytes")
{
   const auto h160 = digest<20>();
   const auto h256 = digest<32>();
   const auto h512 = digest<64>();
   static_assert(std::is_same_v<Checksum160, std::array<std::uint8_t, 20>>);
   static_assert(std::is_same_v<Checksum512, std::array<std::uint8_t, 64>>);

   const std::string bytes160 = "f0f7fe050c131a21282f363d444b525960676e75";
   const std::string bytes256 = bytes160 + "7c838a91989fa6adb4bbc2c9";
   CHECK(pssz(h160) == bytes160);
   CHECK(pssz(h256) == bytes256);
   CHECK(pssz(h512).size() == 128);
   CHECK(pssz(h512).substr(0, 64) == bytes256);
   CHECK(pssz(Checksum256{}) == std::string(64, '0'));
   CHECK_FALSE(psszValid<Checksum256>(bytes256.substr(2)));
   CHECK_FALSE(psszValid<Checksum256>(bytes256 + "00"));
   CHECK_FALSE(psszValid<Checksum160>(bytes256));

   // No framing: a digest is a fixed-width key element.
   CHECK(key(h160) == bytes160);
   CHECK(key(h256) == bytes256);
   CHECK(key(h512).size() == 128);
   CHECK_FALSE(keyValid<Checksum256>(bytes256.substr(2)));
   CHECK(hex(psio::to_key(std::tuple{h160, std::uint8_t{1}})) == bytes160 + "01");

   std::vector<Checksum256> hashes{Checksum256{}, h256};
   Checksum256              high{};
   high.fill(0xff);
   hashes.push_back(high);
   Checksum256 low{};
   low[31] = 1;
   hashes.push_back(low);
   Checksum256 first{};
   first[0] = 1;
   hashes.push_back(first);
   checkKeyOrder(hashes);
}

TEST_CASE("Digests: I-JSON is one hex string")
{
   const auto        h160 = digest<20>();
   const std::string text = R"("F0F7FE050C131A21282F363D444B525960676E75")";
   CHECK(ijson(h160) == text);
   CHECK(ijson(digest<32>()) ==
         R"("F0F7FE050C131A21282F363D444B525960676E757C838A91989FA6ADB4BBC2C9")");
   CHECK(ijson(digest<64>()).size() == 130);
   // Either case is read; upper case is written.
   CHECK(fromIjson<Checksum160>(R"("f0f7fe050c131a21282f363d444b525960676e75")") == h160);

   for (auto bad : {
            R"("F0F7FE050C131A21282F363D444B525960676E")",      // 19 bytes
            R"("F0F7FE050C131A21282F363D444B525960676E7500")",  // 21 bytes
            R"("F0F7FE050C131A21282F363D444B525960676E7")",     // odd digits
            R"("G0F7FE050C131A21282F363D444B525960676E75")",    // not hex
            R"("0xF0F7FE050C131A21282F363D444B525960676E75")",
            "[240,247,254,5,12,19,26,33,40,47,54,61,68,75,82,89,96,103,110,117]",
            "null",
            "0",
        })
   {
      INFO(bad);
      CHECK(ijsonRejected<Checksum160>(bad));
   }
}

// ── Checksum256 ─────────────────────────────────────────────────────────────

namespace
{
   using Bytes32 = std::array<std::uint8_t, 32>;

   struct WithHash
   {
      std::uint32_t              number = 0;
      Checksum256                id;
      std::optional<Checksum256> maybe;
      std::vector<Checksum256>   list;
      std::string                note;
      friend bool                operator==(const WithHash&, const WithHash&) = default;
   };
   PSIO_REFLECT(WithHash, number, id, maybe, list, note)
   struct WithArray
   {
      std::uint32_t          number = 0;
      Bytes32                id{};
      std::optional<Bytes32> maybe;
      std::vector<Bytes32>   list;
      std::string            note;
      friend bool            operator==(const WithArray&, const WithArray&) = default;
   };
   PSIO_REFLECT(WithArray, number, id, maybe, list, note)

   struct HashAndArray
   {
      Checksum256 hash;
      Bytes32     array{};
      friend bool operator==(const HashAndArray&, const HashAndArray&) = default;
   };
   PSIO_REFLECT(HashAndArray, hash, array)

   const std::string digestUpper =
       "F0F7FE050C131A21282F363D444B525960676E757C838A91989FA6ADB4BBC2C9";
   const std::string digestLower =
       "f0f7fe050c131a21282f363d444b525960676e757c838a91989fa6adb4bbc2c9";

   std::string numbersOf(const Bytes32& bytes)
   {
      std::string out = "[";
      for (auto byte : bytes)
         out += (out.size() == 1 ? "" : ",") + std::to_string(byte);
      return out + "]";
   }

   std::string written(const st::Schema&         schema,
                       const st::AnyType&        root,
                       bool                      ijson,
                       std::span<const char>     bytes,
                       const ir::CustomHandlers* handlers)
   {
      std::string text;
      auto        status =
          ijson ? ir::pssz_to_json(schema, root, psio::ijson{}, bytes, text, nullptr, handlers)
                : ir::pssz_to_json(schema, root, psio::json{}, bytes, text, nullptr, handlers);
      if (!status.ok())
         text = "ERROR: " + std::string{status.error().what};

      ir::JsonTranscoder reader(schema, root, handlers);
      std::string        direct;
      auto               status2 = reader.transcode(ijson, bytes, direct);
      if (!status2.ok())
         direct = "ERROR: " + std::string{status2.error().what};
      CHECK(direct == text);
      return text;
   }

   std::string readBack(const st::Schema&         schema,
                        const st::AnyType&        root,
                        bool                      ijson,
                        std::string_view          text,
                        const ir::CustomHandlers* handlers)
   {
      std::vector<char> packed;
      auto              status =
          ijson ? ir::json_to_pssz(schema, root, psio::ijson{}, std::span<const char>{text}, packed,
                                   nullptr, psio::json_parser::automatic, handlers)
                : ir::json_to_pssz(schema, root, psio::json{}, std::span<const char>{text}, packed,
                                   nullptr, psio::json_parser::automatic, handlers);
      if (!status.ok())
         return "REFUSED: " + std::string{status.error().what};
      return hex(packed);
   }
}  // namespace

TEST_CASE("Checksum256: PSSZ and key are its 32 bytes, as the array's are")
{
   static_assert(!std::is_same_v<Checksum256, Bytes32>);
   static_assert(sizeof(Checksum256) == 32);
   static_assert(std::is_trivially_copyable_v<Checksum256>);
   static_assert(std::is_convertible_v<Bytes32, Checksum256>);
   static_assert(std::is_convertible_v<Checksum256, const Bytes32&>);
   static_assert(psio::is_transparent_v<Checksum256>);

   const Bytes32     array = digest<32>();
   const Checksum256 hash  = array;
   CHECK(pssz(array) == digestLower);
   CHECK(pssz(hash) == digestLower);
   CHECK(psio::size_of(psio::pssz{}, hash) == 32);
   CHECK(key(array) == digestLower);
   CHECK(key(hash) == digestLower);
   CHECK(hex(psio::to_key(std::tuple{std::uint16_t{7}, hash, std::uint8_t{1}})) ==
         hex(psio::to_key(std::tuple{std::uint16_t{7}, array, std::uint8_t{1}})));

   CHECK(hash == array);
   const Bytes32 back = hash;
   CHECK(back == array);
   CHECK(hash.size() == 32);
   CHECK(hash[0] == 0xf0);
   CHECK(hash.back() == 0xc9);
   CHECK(std::equal(hash.begin(), hash.end(), array.begin(), array.end()));
   CHECK(std::equal(hash.data(), hash.data() + hash.size(), array.data()));
   Checksum256 filled;
   CHECK(filled == Bytes32{});
   filled.fill(0xff);
   filled[31] = 0;
   CHECK(Checksum256{} < hash);
   CHECK(hash < filled);

   Bytes32 otherArray{};
   otherArray[0]           = 0xab;
   otherArray[31]          = 0xcd;
   const Checksum256 other = otherArray;
   CHECK(pssz(WithHash{7, hash, other, {hash, other, Checksum256{}}, "note"}) ==
         pssz(WithArray{7, array, otherArray, {array, otherArray, Bytes32{}}, "note"}));
   CHECK(pssz(WithHash{1, hash, std::nullopt, {}, ""}) ==
         pssz(WithArray{1, array, std::nullopt, {}, ""}));
}

TEST_CASE("Checksum256: its text is 64 hex digits, in I-JSON and in plain JSON")
{
   const Bytes32     array = digest<32>();
   const Checksum256 hash  = array;
   const std::string text  = "\"" + digestUpper + "\"";

   CHECK(ijson(hash) == text);
   CHECK(ijson(array) == text);
   CHECK(psio::to_json(hash) == text);
   CHECK(psio::to_json(array) == numbersOf(array));
   CHECK(ijson(Checksum256{}) == "\"" + std::string(64, '0') + "\"");

   CHECK(fromIjson<Checksum256>(text) == hash);
   CHECK(fromIjson<Checksum256>("\"" + digestLower + "\"") == hash);
   for (const std::string& bad : {
            "\"" + digestUpper.substr(2) + "\"",
            "\"" + digestUpper + "00\"",
            "\"" + digestUpper.substr(1) + "\"",
            "\"G" + digestUpper.substr(1) + "\"",
            "\"0x" + digestUpper + "\"",
            "\"0x" + digestUpper.substr(2) + "\"",
            std::string{"\"\""},
            numbersOf(array),
            std::string{"null"},
            std::string{"0"},
        })
   {
      INFO(bad);
      CHECK(ijsonRejected<Checksum256>(bad));
   }
}

TEST_CASE("Checksum256: one hex string through a schema where the array is a list")
{
   const Bytes32      array = digest<32>();
   const HashAndArray value{array, array};
   const auto         schema = psio::SchemaBuilder{}.insert<HashAndArray>("HashAndArray").build();
   const st::AnyType  root{st::Type{"HashAndArray"}};

   std::vector<char> bytes;
   REQUIRE(psio::encode_pssz_checked(psio::pssz{}, value, bytes).ok());
   CHECK(hex(bytes) == "40" + digestLower + digestLower);

   ir::CustomHandlers handlers;
   handlers.add<Checksum256>();
   const std::string text    = "\"" + digestUpper + "\"";
   const std::string numbers = numbersOf(array);

   const auto plainWith    = written(schema, root, false, bytes, &handlers);
   const auto plainWithout = written(schema, root, false, bytes, nullptr);
   const auto ijsonWith    = written(schema, root, true, bytes, &handlers);
   const auto ijsonWithout = written(schema, root, true, bytes, nullptr);
   CHECK(plainWith == R"({"hash":)" + text + R"(,"array":)" + numbers + "}");
   CHECK(plainWithout == R"({"hash":)" + numbers + R"(,"array":)" + numbers + "}");
   CHECK(ijsonWith == R"({"hash":)" + text + R"(,"array":)" + text + "}");
   CHECK(ijsonWithout == ijsonWith);
   CHECK(psio::to_json(value) == plainWith);
   CHECK(ijson(value) == ijsonWith);

   const std::string packed = hex(bytes);
   CHECK(readBack(schema, root, false, plainWith, &handlers) == packed);
   CHECK(readBack(schema, root, false, plainWithout, nullptr) == packed);
   CHECK(readBack(schema, root, true, ijsonWith, &handlers) == packed);
   CHECK(readBack(schema, root, true, ijsonWithout, nullptr) == packed);
   CHECK(readBack(schema, root, false, R"({"hash":")" + digestLower + R"(","array":)" + numbers + "}",
                  &handlers) == packed);

   for (const std::string& bad : {
            "\"" + digestUpper.substr(2) + "\"",
            "\"" + digestUpper + "00\"",
            "\"0x" + digestUpper + "\"",
            "\"G" + digestUpper.substr(1) + "\"",
            std::string{"\"\""},
            numbers,
        })
   {
      INFO(bad);
      const auto result =
          readBack(schema, root, false, R"({"hash":)" + bad + R"(,"array":)" + numbers + "}", &handlers);
      CHECK(result.starts_with("REFUSED"));
   }
}

TEST_CASE("Checksum256: optional and in a list, and under a strict table")
{
   const Bytes32 array = digest<32>();
   Checksum256   other;
   other[0]  = 0xab;
   other[31] = 0xcd;
   const WithHash    value{7, array, other, {array, Checksum256{}}, "note"};
   const auto        schema = psio::SchemaBuilder{}.insert<WithHash>("WithHash").build();
   const st::AnyType root{st::Type{"WithHash"}};
   std::vector<char> bytes;
   REQUIRE(psio::encode_pssz_checked(psio::pssz{}, value, bytes).ok());

   const std::string otherText = "AB" + std::string(60, '0') + "CD";
   const std::string expected  = R"({"number":7,"id":")" + digestUpper + R"(","maybe":")" + otherText +
                                 R"(","list":[")" + digestUpper + R"(",")" + std::string(64, '0') +
                                 R"("],"note":"note"})";
   ir::CustomHandlers handlers;
   handlers.add<Checksum256>();
   CHECK(written(schema, root, false, bytes, &handlers) == expected);
   CHECK(written(schema, root, true, bytes, &handlers) == expected);
   CHECK(psio::to_json(value) == expected);
   CHECK(readBack(schema, root, false, expected, &handlers) == hex(bytes));
   CHECK(written(schema, root, false, bytes, nullptr) != expected);

   const WithHash    none{7, array, std::nullopt, {}, ""};
   std::vector<char> noneBytes;
   REQUIRE(psio::encode_pssz_checked(psio::pssz{}, none, noneBytes).ok());
   CHECK(written(schema, root, false, noneBytes, &handlers) ==
         R"({"number":7,"id":")" + digestUpper + R"(","maybe":null,"list":[],"note":""})");

   handlers.require_all = true;
   CHECK(written(schema, root, false, bytes, &handlers) == expected);
   ir::CustomHandlers without;
   without.require_all = true;
   CHECK(written(schema, root, false, bytes, &without).starts_with("ERROR"));
}

// The value and texts of the Rust test of `psibase::schema_handlers()`
// (rust/psibase/tests/service_schema.rs,
// `a_checksum256_is_its_64_hex_digits_through_a_schema`).
TEST_CASE("Checksum256: its 64 hex digits through psibase_types()")
{
   static_assert(psio::schema_custom_id<Checksum256>() == "Checksum256");
   const Bytes32      array = digest<32>();
   const HashAndArray value{array, array};
   const auto         schema = psio::SchemaBuilder{}.insert<HashAndArray>("HashAndArray").build();
   const st::AnyType  root{st::Type{"HashAndArray"}};
   std::vector<char>  bytes;
   REQUIRE(psio::encode_pssz_checked(psio::pssz{}, value, bytes).ok());

   auto              handlers = psibase_types();
   const std::string text     = "\"" + digestUpper + "\"";
   const std::string numbers  = numbersOf(array);
   const std::string plain    = R"({"hash":)" + text + R"(,"array":)" + numbers + "}";
   const std::string strict   = R"({"hash":)" + text + R"(,"array":)" + text + "}";
   CHECK(written(schema, root, false, bytes, &handlers) == plain);
   CHECK(written(schema, root, true, bytes, &handlers) == strict);
   CHECK(psio::to_json(value) == plain);
   CHECK(ijson(value) == strict);
   CHECK(readBack(schema, root, false, plain, &handlers) == hex(bytes));
   CHECK(readBack(schema, root, true, strict, &handlers) == hex(bytes));
   CHECK(readBack(schema, root, false,
                  R"({"hash":")" + digestLower + R"(","array":)" + numbers + "}", &handlers) ==
         hex(bytes));
   CHECK(readBack(schema, root, false, R"({"hash":)" + numbers + R"(,"array":)" + numbers + "}",
                  &handlers)
             .starts_with("REFUSED"));

   handlers.require_all = true;
   CHECK(written(schema, root, false, bytes, &handlers) == plain);
}

// ── Schema ──────────────────────────────────────────────────────────────────

TEST_CASE("Leaf types: the schema IR names each presentation")
{
   const auto schema = psio::SchemaBuilder{}.insert<Leaves>("Leaves").build();

   auto custom = [&](std::string_view member) -> const st::Custom&
   {
      const auto& type = memberType(schema, member);
      REQUIRE(std::holds_alternative<st::Custom>(type.value));
      return std::get<st::Custom>(type.value);
   };
   // A name: the custom id over the record that holds the 64-bit value.
   for (auto [member, id] : {std::pair{"account", "AccountNumber"}, std::pair{"method", "MethodNumber"}})
   {
      INFO(member);
      const auto& node = custom(member);
      CHECK(node.id == id);
      const auto* record = std::get_if<st::Object>(&node.type->resolve(schema)->value);
      REQUIRE(record);
      // Fixed layout: no header, no room for appended members.
      REQUIRE(record->attributes.size() == 1);
      CHECK(record->attributes[0].name == "definitionWillNotChange");
      REQUIRE(record->members.size() == 1);
      CHECK(record->members[0].name == "value");
      const auto* integer = std::get_if<st::Int>(&record->members[0].type->resolve(schema)->value);
      REQUIRE(integer);
      CHECK(integer->bits == 64);
      CHECK_FALSE(integer->isSigned);
   }
   static_assert(psio::schema_custom_v<AccountNumber>);
   static_assert(psio::schema_custom_v<MethodNumber>);
   static_assert(psio::schema_custom_id<AccountNumber>() == "AccountNumber");
   static_assert(psio::schema_custom_id<MethodNumber>() == "MethodNumber");

   // Time: PSIO's built-in presentations over the signed 64-bit tick count.
   for (auto [member, id] :
        {std::pair{"sec", "time-point-seconds"}, std::pair{"usec", "time-point-micros"},
         std::pair{"seconds", "duration-seconds"}, std::pair{"micros", "duration-micros"}})
   {
      INFO(member);
      const auto& node = custom(member);
      CHECK(node.id == id);
      const auto* integer = std::get_if<st::Int>(&node.type->resolve(schema)->value);
      REQUIRE(integer);
      CHECK(integer->bits == 64);
      CHECK(integer->isSigned);
   }

   // Digests: hex over a fixed array of N octets.
   for (auto [member, length] : {std::pair{"hash160", 20}, std::pair{"hash512", 64}})
   {
      INFO(member);
      const auto& node = custom(member);
      CHECK(node.id == "hex");
      const auto* array = std::get_if<st::Array>(&node.type->resolve(schema)->value);
      REQUIRE(array);
      CHECK(array->len == static_cast<std::uint64_t>(length));
   }
   {
      const auto& node = custom("hash256");
      CHECK(node.id == "Checksum256");
      const auto* inner = std::get_if<st::Custom>(&node.type->resolve(schema)->value);
      REQUIRE(inner);
      CHECK(inner->id == "hex");
      const auto* array = std::get_if<st::Array>(&inner->type->resolve(schema)->value);
      REQUIRE(array);
      CHECK(array->len == 32);
   }
   static_assert(psio::schema_custom_v<Checksum256>);
   static_assert(psio::schema_custom_id<Checksum256>() == "Checksum256");
   static_assert(!psio::schema_custom_v<Checksum160>);
}

TEST_CASE("Leaf types: schema-driven codecs agree with the typed ones")
{
   const auto        schema = psio::SchemaBuilder{}.insert<Leaves>("Leaves").build();
   const st::AnyType root{st::Type{"Leaves"}};
   const Leaves      value{AccountNumber{"alice"}, MethodNumber{"transfer"}, instant,
                           instantUSec,            Seconds{5},               MicroSeconds{-6},
                           digest<20>(),           digest<32>(),             digest<64>()};

   std::vector<char> bytes;
   REQUIRE(psio::encode_pssz_checked(psio::pssz{}, value, bytes).ok());
   // The names and the times are inline, fixed width. The record's header is
   // one byte (the type-derived width): 1 + 8 * 6 + 20 + 32 + 64.
   CHECK(bytes.size() == 165);
   CHECK(hex(bytes).substr(0, 2 + 16 + 16) == "a4" "00000000008f1709" "000000000000e077");
   REQUIRE(psio::validate<Leaves>(psio::pssz{}, std::span<const char>{bytes}).ok());
   CHECK(psio::decode<Leaves>(psio::pssz{}, std::span<const char>{bytes}) == value);
   REQUIRE(ir::validate_pssz(schema, root, std::span<const char>{bytes}).ok());

   const std::string typed = ijson(value);
   CHECK(typed.starts_with(
       R"({"account":"alice","method":"transfer","sec":"2026-11-22T10:15:30Z",)"
       R"("usec":"2026-11-22T10:15:30.123456Z","seconds":5,"micros":-6,)"
       R"("hash160":"F0F7FE050C131A21282F363D444B525960676E75",)"));

   // The types' own text adapters are the handlers of their custom ids;
   // time and hex need none, also under a strict registry.
   ir::CustomHandlers handlers;
   handlers.add<AccountNumber>().add<MethodNumber>().add<Checksum256>();
   handlers.require_all = true;
   std::string text;
   REQUIRE(ir::pssz_to_json(schema, root, psio::ijson{}, std::span<const char>{bytes}, text, nullptr,
                            &handlers)
               .ok());
   CHECK(text == typed);
   std::vector<char> packed;
   REQUIRE(ir::json_to_pssz(schema, root, psio::ijson{}, std::span<const char>{typed}, packed,
                            nullptr, psio::json_parser::automatic, &handlers)
               .ok());
   CHECK(packed == bytes);

   // With the handler registered, an invalid name is rejected through the schema too.
   std::string bad = typed;
   bad.replace(bad.find("alice"), 5, "Alice");
   packed.clear();
   CHECK_FALSE(ir::json_to_pssz(schema, root, psio::ijson{}, std::span<const char>{bad}, packed,
                                nullptr, psio::json_parser::automatic, &handlers)
                   .ok());

   // Without handlers a name is its wire type's text (the record), which
   // reads back to the same bytes.
   text.clear();
   REQUIRE(ir::pssz_to_json(schema, root, psio::ijson{}, std::span<const char>{bytes}, text).ok());
   CHECK(text.starts_with(
       R"({"account":{"value":"655149500968468480"},"method":{"value":"8637904085296611328"},)"));
   packed.clear();
   REQUIRE(ir::json_to_pssz(schema, root, psio::ijson{}, std::span<const char>{text}, packed).ok());
   CHECK(packed == bytes);
}

// ── TokenName, ContentId ────────────────────────────────────────────────────

namespace
{
   // The record of rust/psibase/tests/service_schema.rs
   // (`a_token_name_and_a_content_id_are_their_texts_through_a_schema`).
   struct Named
   {
      AccountNumber issuer;
      TokenName     name;
      ContentId     icon;
      friend bool   operator==(const Named&, const Named&) = default;
   };
   PSIO_REFLECT(Named, issuer, name, icon)
}  // namespace

// The numbers and texts here are the ones the Rust test of
// `psibase::schema_handlers()` (rust/psibase/tests/service_schema.rs) and the
// test of the browser host's table (packages/user/Supervisor/ui/src/host/
// pql.test.ts) hold: one value, three readers.
TEST_CASE("TokenName and ContentId: their texts through psibase_types()")
{
   static_assert(psio::schema_custom_id<TokenName>() == "TokenName");
   static_assert(psio::schema_custom_id<ContentId>() == "ContentId");

   // 1, raw, sha2-256, 32 bytes: 0, 1, 2 ... 31.
   site_files::Handle handle{1, 0x55, 0x12, 32};
   for (std::size_t i = 0; i < 32; ++i)
      handle[4 + i] = static_cast<std::uint8_t>(i);
   const std::string icon = "bafkreiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4";
   const std::string handleHex =
       "01551220000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
   CHECK(site_files::handleToString(handle) == icon);
   CHECK(site_files::handleFromString(icon) == handle);

   const auto name = TokenName::fromExact("usd-savings");
   REQUIRE(name.has_value());
   CHECK(name->value == 13531888208054955ull);
   const Named value{AccountNumber{"mybank"}, *name, ContentId{handle}};

   const auto        schema = psio::SchemaBuilder{}.insert<Named>("Named").build();
   const st::AnyType root{st::Type{"Named"}};
   // The schema names each by its id, over the record Rust declares.
   {
      const auto& object = std::get<st::Object>(root.resolve(schema)->value);
      REQUIRE(object.members.size() == 3);
      const auto* nameNode = std::get_if<st::Custom>(&object.members[1].type->resolve(schema)->value);
      REQUIRE(nameNode);
      CHECK(nameNode->id == "TokenName");
      const auto* iconNode = std::get_if<st::Custom>(&object.members[2].type->resolve(schema)->value);
      REQUIRE(iconNode);
      CHECK(iconNode->id == "ContentId");
      const auto* record = std::get_if<st::Object>(&iconNode->type->resolve(schema)->value);
      REQUIRE(record);
      REQUIRE(record->members.size() == 1);
      CHECK(record->members[0].name == "bytes");
   }

   std::vector<char> bytes;
   REQUIRE(psio::encode_pssz_checked(psio::pssz{}, value, bytes).ok());
   // The record's one header byte, then the account's 8 bytes, the name's 8
   // and the content id's 36, inline.
   CHECK(hex(bytes) == "34" "000000004ca1ba48" "ab0ac83d2e133000" + handleHex);

   const std::string typed = ijson(value);
   CHECK(typed == R"({"issuer":"mybank","name":"usd-savings","icon":")" + icon + R"("})");

   const auto  handlers = psibase_types();
   std::string text;
   REQUIRE(ir::pssz_to_json(schema, root, psio::ijson{}, std::span<const char>{bytes}, text, nullptr,
                            &handlers)
               .ok());
   CHECK(text == typed);
   std::vector<char> packed;
   REQUIRE(ir::json_to_pssz(schema, root, psio::ijson{}, std::span<const char>{typed}, packed,
                            nullptr, psio::json_parser::automatic, &handlers)
               .ok());
   CHECK(packed == bytes);

   // Text that is no name, and text that is no content id, is no value:
   // through the schema as for the type.
   auto refused = [&](std::string_view from, std::string_view to)
   {
      std::string bad = typed;
      const auto  at  = bad.find(from);
      REQUIRE(at != std::string::npos);
      bad.replace(at, from.size(), to);
      INFO(bad);
      CHECK(ijsonRejected<Named>(bad));
      std::vector<char> out;
      CHECK_FALSE(ir::json_to_pssz(schema, root, psio::ijson{}, std::span<const char>{bad}, out,
                                   nullptr, psio::json_parser::automatic, &handlers)
                      .ok());
   };
   for (std::string_view bad : {"USD", "1usd", "usd--savings", "abcdefghijklmnopqrs", ""})
      refused("usd-savings", bad);
   // The record under the id is not the value either.
   refused(R"("usd-savings")", R"({"value":"13531888208054955"})");

   // A NUMBER THAT IS NO NAME'S CODE is written as its number, `#<decimal
   // digits>`, never as the text it decodes to, which is another name's:
   // 1099522116011 decodes to "usd" and is not the code of "usd" (10488235).
   // 0 is no name either. `#<digits>` is not read: only a name's text is a
   // value. (The same number and text as the Rust and browser tests.)
   {
      CHECK(psio::number_to_name(1099522116011ull) == "usd");
      CHECK(psio::name_to_number("usd") == 10488235ull);
      for (const auto& [number, written] :
           {std::pair<std::uint64_t, std::string_view>{1099522116011ull, "#1099522116011"},
            std::pair<std::uint64_t, std::string_view>{0, "#0"},
            std::pair<std::uint64_t, std::string_view>{~std::uint64_t{0}, "#18446744073709551615"}})
      {
         const Named stray{AccountNumber{"mybank"}, TokenName{number}, ContentId{handle}};
         CHECK_FALSE(stray.name.text().has_value());
         std::string expected = typed;
         expected.replace(expected.find("usd-savings"), 11, written);
         // (Written by the type itself; what it writes does not read back.)
         std::string written_;
         REQUIRE(psio::encode_json_checked(psio::ijson{}, stray, written_).ok());
         CHECK(written_ == expected);
         std::vector<char> packedStray;
         REQUIRE(psio::encode_pssz_checked(psio::pssz{}, stray, packedStray).ok());
         std::string throughSchema;
         REQUIRE(ir::pssz_to_json(schema, root, psio::ijson{}, std::span<const char>{packedStray},
                                  throughSchema, nullptr, &handlers)
                     .ok());
         CHECK(throughSchema == expected);
         refused("usd-savings", written);
      }
      for (std::string_view bad : {"#10488235", "#", "1099522116011"})
         refused("usd-savings", bad);
   }
   std::string upper = icon;
   for (char& c : upper)
      c = (c >= 'a' && c <= 'z') ? static_cast<char>(c - 'a' + 'A') : c;
   // (The last: another codec than raw and dag-pb, written as a content id is.)
   for (std::string_view bad :
        {std::string_view{handleHex}, std::string_view{"bafk"}, std::string_view{upper},
         std::string_view{""},
         std::string_view{"bafyreiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4"}})
      refused(icon, bad);
   // Bits left over after the 36 bytes: the last character carries two.
   {
      std::string spare = icon;
      spare.back()      = static_cast<char>(spare.back() + 1);
      CHECK_FALSE(site_files::handleFromString(spare).has_value());
      refused(icon, spare);
   }
}

// ── Amount, Volume, Tag ─────────────────────────────────────────────────────

namespace
{
   // The record of rust/psibase/tests/service_schema.rs
   // (`an_amount_a_volume_and_a_tag_are_their_digits_in_a_string_through_a_schema`).
   struct Sums
   {
      Amount      amount;
      Volume      volume;
      Tag         tag;
      friend bool operator==(const Sums&, const Sums&) = default;
   };
   PSIO_REFLECT(Sums, amount, volume, tag)

   // Read at compile time: the rule is one function.
   static_assert(Amount::fromText("18446744073709551615")->value == ~std::uint64_t{0});
   static_assert(!Amount::fromText("18446744073709551616"));
   static_assert(Volume::fromText("340282366920938463463374607431768211455")->value ==
                 ~psio::uint128{0});
   static_assert(!Volume::fromText("340282366920938463463374607431768211456"));
   static_assert(Tag::fromText("0")->value == 0);
   static_assert(!Tag::fromText("") && !Tag::fromText("00") && !Tag::fromText("01"));
   static_assert(psio::is_transparent_v<Amount> && psio::is_transparent_v<Volume> &&
                 psio::is_transparent_v<Tag>);

   // A transfer's number: its digits, and its high half is its block's time.
   static_assert(Seq::fromText("17293822569102704647")->value == 0xf000'0000'0000'0007ull);
   static_assert(!Seq::fromText("") && !Seq::fromText("07") && !Seq::fromText("-1") &&
                 !Seq::fromText("18446744073709551616"));
   static_assert(Seq{0xf000'0000'0000'0007ull}.seconds() == 0xf000'0000u);
   static_assert(psio::is_transparent_v<Seq>);

   struct Numbered
   {
      Seq         seq;
      friend bool operator==(const Numbered&, const Numbered&) = default;
   };
   PSIO_REFLECT(Numbered, seq)
}  // namespace

// A `Seq` is written as its digits in a string by typed code and through
// `psibase_types()` alike, and read back from them: also above 2^63, where
// a reader that took it for a signed number would go wrong.
TEST_CASE("Seq: its digits in a string through psibase_types()")
{
   static_assert(psio::schema_custom_id<Seq>() == "Seq");
   const Numbered    value{Seq{0xf000'0000'0000'0007ull}};
   const std::string typed = R"({"seq":"17293822569102704647"})";
   CHECK(ijson(value) == typed);
   CHECK(psio::to_json(value) == typed);

   const auto        schema = psio::SchemaBuilder{}.insert<Numbered>("Numbered").build();
   const st::AnyType root{st::Type{"Numbered"}};
   std::vector<char> bytes;
   REQUIRE(psio::encode_pssz_checked(psio::pssz{}, value, bytes).ok());
   const auto  handlers = psibase_types();
   std::string text;
   REQUIRE(ir::pssz_to_json(schema, root, psio::ijson{}, std::span<const char>{bytes}, text,
                            nullptr, &handlers)
               .ok());
   CHECK(text == typed);
   std::vector<char> packed;
   REQUIRE(ir::json_to_pssz(schema, root, psio::ijson{}, std::span<const char>{typed}, packed,
                            nullptr, psio::json_parser::automatic, &handlers)
               .ok());
   CHECK(packed == bytes);
   // A bare number, and digits with a leading zero, are no Seq.
   for (std::string_view bad : {R"({"seq":7})", R"({"seq":"07"})", R"({"seq":""})"})
   {
      std::vector<char> out;
      CHECK_FALSE(ir::json_to_pssz(schema, root, psio::ijson{}, std::span<const char>{bad}, out,
                                   nullptr, psio::json_parser::automatic, &handlers)
                      .ok());
   }
}

// The numbers and texts here are the ones the Rust test of
// `psibase::schema_handlers()` (rust/psibase/tests/service_schema.rs) and the
// test of the browser host's table (packages/user/Supervisor/ui/src/host/
// pql.test.ts) hold: one value, three readers.
//
// THE FAULT this keeps out: with no handler for the id, the node's text door
// answered a volume as a JSON number (a reader that holds numbers as floats
// loses its digits above 2^53) and an amount or a tag as a bare number where
// typed code writes a string.
TEST_CASE("Amount, Volume and Tag: their digits in a string through psibase_types()")
{
   static_assert(psio::schema_custom_id<Amount>() == "Amount");
   static_assert(psio::schema_custom_id<Volume>() == "Volume");
   static_assert(psio::schema_custom_id<Tag>() == "Tag");

   const std::string amount = "18446744073709551615";
   const std::string volume = "340282366920938463463374607431768211455";
   const Sums        value{Amount{~std::uint64_t{0}}, Volume{~psio::uint128{0}}, Tag{}};

   const auto        schema = psio::SchemaBuilder{}.insert<Sums>("Sums").build();
   const st::AnyType root{st::Type{"Sums"}};
   // The schema names each by its id, over the integer Rust declares.
   {
      const auto& object = std::get<st::Object>(root.resolve(schema)->value);
      REQUIRE(object.members.size() == 3);
      const char*         ids[]  = {"Amount", "Volume", "Tag"};
      const std::uint32_t bits[] = {64, 128, 64};
      for (std::size_t i = 0; i < 3; ++i)
      {
         INFO(ids[i]);
         const auto* node = std::get_if<st::Custom>(&object.members[i].type->resolve(schema)->value);
         REQUIRE(node);
         CHECK(node->id == ids[i]);
         const auto* integer = std::get_if<st::Int>(&node->type->resolve(schema)->value);
         REQUIRE(integer);
         CHECK(integer->bits == bits[i]);
         CHECK(!integer->isSigned);
      }
   }

   std::vector<char> bytes;
   REQUIRE(psio::encode_pssz_checked(psio::pssz{}, value, bytes).ok());
   // The record's one header byte, then 8, 16 and 8 bytes, inline.
   CHECK(hex(bytes) == "20" "ffffffffffffffff" "ffffffffffffffffffffffffffffffff" "0000000000000000");

   const std::string typed = ijson(value);
   CHECK(typed == R"({"amount":")" + amount + R"(","volume":")" + volume + R"(","tag":"0"})");
   // In plain JSON as in interoperable JSON: the same strings.
   CHECK(psio::to_json(value) == typed);

   const auto handlers = psibase_types();
   auto       written  = [&](auto format, std::span<const char> from)
   {
      std::string text;
      REQUIRE(ir::pssz_to_json(schema, root, format, from, text, nullptr, &handlers).ok());
      return text;
   };
   auto read = [&](auto format, std::string_view text, std::vector<char>& out)
   {
      return ir::json_to_pssz(schema, root, format, std::span<const char>{text}, out, nullptr,
                              psio::json_parser::automatic, &handlers)
          .ok();
   };
   CHECK(written(psio::ijson{}, bytes) == typed);
   CHECK(written(psio::json{}, bytes) == typed);
   for (bool interoperable : {true, false})
   {
      std::vector<char> packed;
      REQUIRE((interoperable ? read(psio::ijson{}, typed, packed) : read(psio::json{}, typed, packed)));
      CHECK(packed == bytes);
   }

   // Other values: small ones, the first number a float does not hold
   // (2^53 + 1), and a tag that is one.
   {
      const std::string small = R"({"amount":"12345","volume":"9007199254740993","tag":"7"})";
      const auto        raw   = unhex("20" "3930000000000000" "01000000000020000000000000000000"
                                      "0700000000000000");
      CHECK(written(psio::ijson{}, raw) == small);
      CHECK(written(psio::json{}, raw) == small);
      std::vector<char> packed;
      REQUIRE(read(psio::ijson{}, small, packed));
      CHECK(packed == raw);
      Sums back;
      REQUIRE(psio::decode_json_checked(psio::ijson{}, std::string_view{small}, back).ok());
      CHECK(back == Sums{Amount{12345}, Volume{(1ull << 53) + 1}, Tag{7}});
   }

   // What is not the digits of a number written once is no value: through
   // the schema as for the type. `from` is the member's whole value in
   // `typed`, quotes included.
   auto refused = [&](std::string_view from, std::string_view to)
   {
      std::string bad = typed;
      const auto  at  = bad.find(from);
      REQUIRE(at != std::string::npos);
      bad.replace(at, from.size(), to);
      INFO(bad);
      CHECK(ijsonRejected<Sums>(bad));
      std::vector<char> out;
      CHECK_FALSE(read(psio::ijson{}, bad, out));
      out.clear();
      CHECK_FALSE(read(psio::json{}, bad, out));
   };
   // An empty text, a leading zero, a sign, a space, a fraction, an
   // exponent, hex, digits of another script, a letter: the list of the Rust
   // test.
   const std::vector<std::string> notDigits = {"",   "00",  "01",   "+1",       "-1", "-0", " 1",
                                               "1 ", "1.0", "1e3",  "0x10", "\u0661", "1a"};
   struct Member
   {
      std::string              from;
      bool                     named;  // `from` holds the member's name
      std::vector<std::string> more;
   };
   const std::vector<Member> members = {
       // 2^64, and a number of 21 digits.
       {"\"" + amount + "\"", false, {"18446744073709551616", "100000000000000000000"}},
       // 2^128, and a number of 40 digits.
       {"\"" + volume + "\"",
        false,
        {"340282366920938463463374607431768211456", "1000000000000000000000000000000000000000"}},
       {R"("tag":"0")", true, {"18446744073709551616", "100000000000000000000"}},
   };
   for (const auto& member : members)
   {
      auto quoted = [&](const std::string& bad, bool bare = false)
      {
         const std::string q = bare ? "" : "\"";
         return (member.named ? std::string{R"("tag":)"} : std::string{}) + q + bad + q;
      };
      for (const auto& bad : notDigits)
         refused(member.from, quoted(bad));
      for (const auto& bad : member.more)
         refused(member.from, quoted(bad));
      // A bare number is not the value either: a reader is never given
      // sometimes a number and sometimes a string.
      refused(member.from, quoted("5", true));
   }
}
