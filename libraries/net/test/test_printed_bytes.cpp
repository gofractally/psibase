#include "test_util.hpp"

#include <sstream>

// How the tests print bytes (test_util.hpp, printed_bytes). What it is for:
// a comparison of bytes that fails has to show the two values. With Catch2's
// own printing of a range of char it did not, when a byte was 0xff: the
// console reporter threw, or the program ended with a signal.

namespace
{
   // No byte of 0x80 and above
   bool plain(const std::string& text)
   {
      for (unsigned char c : text)
         if (c >= 0x80)
            return false;
      return true;
   }
   // What the console reporter does with the text of a comparison
   std::string wrapped(const std::string& text)
   {
      std::ostringstream out;
      out << Catch::TextFlow::Column(text).indent(2);
      return out.str();
   }
}  // namespace

TEST_CASE("a comparison of bytes that hold 0xff is printed, both values, and nothing is thrown",
          "[printed-bytes]")
{
   const std::vector<char> a(400, '\xff');
   const std::vector<char> b(400, '\xfe');
   // (the text of `CHECK(a == b)` when it fails, as Catch2 makes it)
   const auto text = Catch::Detail::stringify(a) + " == " + Catch::Detail::stringify(b);
   CHECK(plain(text));
   std::string shown;
   REQUIRE_NOTHROW(shown = wrapped(text));
   CHECK(shown.find("400 bytes: ffffffff ffffffff") != std::string::npos);
   CHECK(shown.find("400 bytes: fefefefe fefefefe") != std::string::npos);
   // the same for the other kinds of bytes the tests compare
   const std::vector<unsigned char> c(400, 0xff);
   for (const auto& other :
        {Catch::Detail::stringify(c), Catch::Detail::stringify(std::span<const char>{a}),
         Catch::Detail::stringify(std::span<const unsigned char>{c}),
         Catch::Detail::stringify(std::vector{a, b}),
         Catch::Detail::stringify(std::vector{c, c})})
   {
      CHECK(plain(other));
      REQUIRE_NOTHROW(shown = wrapped(other));
      CHECK(shown.find("400 bytes: ffffffff ffffffff") != std::string::npos);
   }
}

TEST_CASE("bytes are printed as how many they are and in hex, a long value cut",
          "[printed-bytes]")
{
   using Catch::Detail::stringify;
   CHECK(stringify(std::vector<char>{}) == "0 bytes");
   CHECK(stringify(std::vector<char>{'\x7f'}) == "1 byte: 7f");
   CHECK(stringify(std::vector<char>{1, 2, 3, 4, '\xff'}) == "5 bytes: 01020304 ff");
   CHECK(stringify(std::vector<unsigned char>{0, 0x80, 0xff}) == "3 bytes: 0080ff");
   const std::vector<char> five{1, 2, 3, 4, '\xff'};
   CHECK(stringify(std::span<const char>{five}) == "5 bytes: 01020304 ff");
   CHECK(stringify(std::vector{five, five}) == "{ 5 bytes: 01020304 ff, 5 bytes: 01020304 ff }");
   // All of a value of up to 4096 bytes, the first 128 of a longer one
   const auto whole = stringify(std::vector<char>(4096, '\xab'));
   CHECK(whole.starts_with("4096 bytes: abababab abababab "));
   CHECK(whole.ends_with(" abababab"));
   CHECK(whole.size() == std::string("4096 bytes: ").size() + 2 * 4096 + 1023);
   const auto cut = stringify(std::vector<char>(4097, '\xab'));
   CHECK(cut.starts_with("4097 bytes: abababab abababab "));
   CHECK(cut.ends_with("abababab ... (the first 128)"));
   CHECK(cut.size() == std::string("4097 bytes: ").size() + 2 * 128 + 31 +
                           std::string(" ... (the first 128)").size());
}

TEST_CASE("sameBytesAs says where two values first differ", "[printed-bytes]")
{
   std::vector<char> made(5000, '\xff');
   const auto        expected = made;
   CHECK_THAT(made, sameBytesAs(expected));
   {
      const auto same = sameBytesAs(expected);
      CHECK(same.match(made));
      CHECK(same.describe().starts_with("is 5000 bytes: ffffffff "));
      CHECK(same.describe().ends_with(" ... (the first 128)"));
   }
   made[700] = 1;
   made[701] = 2;
   {
      const auto same = sameBytesAs(expected);
      CHECK(!same.match(made));
      CHECK(same.describe().ends_with(
          " ... (the first 128); they first differ at index 700: 0102ffff ffffffff ffffffff "
          "ffffffff against ffffffff ffffffff ffffffff ffffffff"));
      CHECK(plain(same.describe()));
      // (bytes of another kind on the other side)
      CHECK(!same.match(std::vector<unsigned char>(made.begin(), made.end())));
   }
   {
      const auto same = sameBytesAs(std::vector<char>(4998, '\xff'));
      made            = expected;
      CHECK(!same.match(made));
      CHECK(same.describe().ends_with(
          "; the first 4998 bytes are the same, and 5000 bytes stand against 4998 bytes"));
   }
   {
      const std::vector<char> end(expected.begin(), expected.begin() + 4999);
      made        = expected;
      made.back() = 0;
      CHECK(!sameBytesAs(expected).match(end));
      const auto same = sameBytesAs(expected);
      CHECK(!same.match(made));
      CHECK(same.describe().ends_with("; they first differ at index 4999: 00 against ff"));
   }
}
