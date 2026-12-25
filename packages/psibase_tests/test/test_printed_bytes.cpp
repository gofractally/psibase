// How a test module prints bytes.
//
// Every entry of a test module is run with -s, which prints both sides of
// every comparison, also of one that passes. Catch2 prints a list of char
// one element at a time, and a char of 0x80 and above as the byte itself.
// Its console reporter (3.8.1) does not get through every such text: the
// run ends in std::length_error, in the middle of the test program, with
// nothing wrong in what was compared. So the tester's header prints a
// list of bytes as how many they are and in hex.

#include <catch2/catch_all.hpp>
#include <psibase/tester.hpp>

#include <string>
#include <string_view>
#include <vector>

namespace
{
   std::vector<char> fromHex(std::string_view text)
   {
      auto digit = [](char c) { return c <= '9' ? c - '0' : c - 'a' + 10; };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(digit(text[i]) * 16 + digit(text[i + 1])));
      return result;
   }

   // 209 bytes (the size of a block header that stopped a run). Printed one
   // char at a time, this list ends the reporter.
   constexpr std::string_view stoppedTheReporter =
       "c90fecb721ecbfc0f9e88b8bb8c839b7deac7edb3738c0e94cbdf26f95831313"
       "092d3bd827c5b886d07ddefcec01f9beca39dea0aaa212553883ffbe905aadb4"
       "21431df67a2cc46fbe1213d1ad4c93fc94529702eb9c5d649a5d976477dd29f4"
       "77de147d101a083f6e3ec736e39c763c306cfd05ac05fcffa4c2800b74dd4925"
       "e4b2d26b0423eff53e41a7ff3463af18907bfdfec63293dbc9aa18d56933b927"
       "ce4bbace9a5a7a8bce4fe02dff845b6f2235a097cfc5f87220b630cc9860d684"
       "d0e7bd67932a7093270f082806fb3a5b0d";
}  // namespace

TEST_CASE("a comparison of equal lists of bytes is printed", "[printed-bytes]")
{
   const auto bytes = fromHex(stoppedTheReporter);
   REQUIRE(bytes.size() == 209);
   // (0xff is in it. Compared as a number: one char of that value is
   // printed as another letter)
   REQUIRE(static_cast<unsigned>(static_cast<unsigned char>(bytes[58])) == 0xffu);
   const auto same = bytes;
   CHECK(bytes == same);
}

TEST_CASE("a list of bytes is printed as its length and hex", "[printed-bytes]")
{
   CHECK(Catch::Detail::stringify(std::vector<char>{'\xff', '\0', 'a', '\x1b', '\x80'}) ==
         "5 bytes: ff00611b 80");
   CHECK(Catch::Detail::stringify(std::vector<char>{'\x7f'}) == "1 byte: 7f");
   CHECK(Catch::Detail::stringify(std::vector<char>{}) == "0 bytes");
}
