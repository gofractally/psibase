#include <catch2/catch_all.hpp>
#include <psibase/base64.hpp>
#include <psibase/jwt.hpp>

#include <string>
#include <string_view>

using namespace psibase;

// A token comes from outside: a cookie or a header that anybody can set.
// Text that is not one is "no token", never an abort
// (gofractally/psibase#2383: a request with such a cookie was answered 500).

TEST_CASE("base64url: text from outside is decoded or refused, never an abort")
{
   CHECK(tryFromBase64Url("") == std::string{});
   CHECK(tryFromBase64Url("YWJj") == std::string{"abc"});
   CHECK(tryFromBase64Url("YWI") == std::string{"ab"});
   CHECK(tryFromBase64Url(toBase64Url("\x00\xff\x10 any bytes")) ==
         std::string{"\x00\xff\x10 any bytes"});
   // Not of the alphabet
   for (std::string_view bad : {"a b", "ab+/", "ab=", "ab==", "a.b", "\xff\xff", "ab\n"})
   {
      INFO(bad);
      CHECK(!tryFromBase64Url(bad));
   }
   // Of the alphabet, with a length no bytes encode to
   for (std::string_view bad : {"a", "abcde"})
   {
      INFO(bad);
      CHECK(!tryFromBase64Url(bad));
   }
}

TEST_CASE("login token: what is not a token is no token")
{
   const std::string     secret(32, 'k');
   const JWTKey          key{secret};
   const std::string     good = encodeJWT(key, R"({"sub":"alice"})");
   REQUIRE(decodeJWT(key, good) == std::string{R"({"sub":"alice"})"});

   const auto firstDot  = good.find('.');
   const auto secondDot = good.find('.', firstDot + 1);
   const auto header    = good.substr(0, firstDot);
   const auto payload   = good.substr(firstDot + 1, secondDot - firstDot - 1);
   const auto signature = good.substr(secondDot + 1);

   for (const std::string& bad :
        {std::string{}, std::string{"abc"}, std::string{"abc.def"}, std::string{"abc.def.ghi"},
         std::string{".."}, std::string{"a b.c d.e f"}, header + "." + payload + ".",
         header + "." + payload + "." + signature + "x", header + "." + payload + ".!!!!",
         "!!!." + payload + "." + signature, header + ".!!!." + signature,
         header + "." + payload + "x." + signature, std::string(4096, '.'),
         std::string("\xff\xfe.\xff.\xff")})
   {
      INFO(bad);
      CHECK(!decodeJWT(key, bad));
   }
   // Another key's token
   const std::string other(32, 'j');
   CHECK(!decodeJWT(JWTKey{other}, good));
}
