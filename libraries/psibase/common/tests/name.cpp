#include <catch2/catch_all.hpp>
#include <iostream>
#include <psibase/AccountNumber.hpp>
#include <psibase/MethodNumber.hpp>

TEST_CASE("invalid-account-names-are-zeroed")
{
   auto acc = psibase::AccountNumber("");
   REQUIRE(acc.value == 0);

   acc = psibase::AccountNumber("?");
   REQUIRE(acc.value == 0);

   acc = psibase::AccountNumber("what?");
   REQUIRE(acc.value == 0);

   acc = psibase::AccountNumber("?what");
   REQUIRE(acc.value == 0);

   acc = psibase::AccountNumber("eaorintsl?");
   REQUIRE(acc.value == 0);

   acc = psibase::AccountNumber("????");
   REQUIRE(acc.value == 0);

   acc = psibase::AccountNumber("abcdefghijklmnopqrstuvwxyz");
   REQUIRE(acc.value == 0);
}

TEST_CASE("valid-account-names-check")
{
   CHECK(psibase::AccountNumber("a").value == 331048532879956736);
   CHECK(psibase::AccountNumber("b").value == 364153386167952384);
   CHECK(psibase::AccountNumber("c").value == 397258239455948032);
   CHECK(psibase::AccountNumber("abc123").value == 342084831226198272);
   CHECK(psibase::AccountNumber("spiderman").value == 950660654012764416);
   CHECK(psibase::AccountNumber("brucewayne").value == 389958816282596608);
   CHECK(psibase::AccountNumber("a+0").value == 331048532879956736);
   CHECK(psibase::AccountNumber("a+42").value == 331048532879956736 + 42);
   CHECK(psibase::AccountNumber("a+9").value == 331048532879956736 + 9);
   CHECK(psibase::AccountNumber("a+90").value == 331048532879956736 + 90);
   CHECK(psibase::AccountNumber("spiderman+255").value == 950660654012764416 + 255);
}

TEST_CASE("convert-account-names-back-to-string")
{
   CHECK(psibase::AccountNumber(331048532879956736).str() == "a");
   CHECK(psibase::AccountNumber(364153386167952384).str() == "b");
   CHECK(psibase::AccountNumber(397258239455948032).str() == "c");
   CHECK(psibase::AccountNumber(342084831226198272).str() == "abc123");
   CHECK(psibase::AccountNumber(950660654012764416).str() == "spiderman");
   CHECK(psibase::AccountNumber(389958816282596608).str() == "brucewayne");
   CHECK(psibase::AccountNumber(331048532879956736 + 42).str() == "a+42");
   CHECK(psibase::AccountNumber(331048532879956736 + 9).str() == "a+9");
   CHECK(psibase::AccountNumber(331048532879956736 + 90).str() == "a+90");
   CHECK(psibase::AccountNumber(950660654012764416 + 255).str() == "spiderman+255");
   CHECK(psibase::AccountNumber(0).str() == "");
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
   REQUIRE(fallback.str() == "#d1a24054a986cd32");
   REQUIRE(MethodNumber{fallback.str()} == fallback);
   REQUIRE(MethodNumber{0}.str().empty());
}
