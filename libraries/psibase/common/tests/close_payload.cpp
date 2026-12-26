#include <catch2/catch_all.hpp>
#include <psibase/WebSocket.hpp>

#include <string>
#include <string_view>
#include <vector>

using namespace psibase;

// The payload a service gives the frame that closes its WebSocket
// (psibase/WebSocket.hpp, WebSocketFlags::close): 2 bytes of code, the high
// byte first, then the reason. The node checks its form with one function,
// closePayloadRefusal, where socketSend is entered; both node programs say
// the same three sentences.

namespace
{
   const std::string_view noCode     = "a close frame's payload starts with its 2-byte code";
   const std::string_view notService = "a service's close code is 4000 to 4999";
   const std::string_view notText    = "a close frame's reason is at most 123 bytes of UTF-8";

   std::string_view refusalOf(std::uint16_t code, std::string_view reason)
   {
      return closePayloadRefusal(closePayload(code, reason));
   }
   std::string_view refusalOf(std::string_view payload)
   {
      return closePayloadRefusal(std::vector<char>(payload.begin(), payload.end()));
   }
}  // namespace

TEST_CASE("close frame payload: the code's high byte first, then the reason")
{
   // 4401 is 0x1131
   CHECK(closePayload(4401, "no") == std::vector<char>{0x11, 0x31, 'n', 'o'});
   CHECK(closePayload(4000, "") == std::vector<char>{0x0f, static_cast<char>(0xa0)});
   CHECK(closeCodeOf(closePayload(4401, "no")) == 4401);
   CHECK(closeCodeOf(closePayload(4999, "")) == 4999);
}

TEST_CASE("close frame payload: what the node takes")
{
   // Both ends of the codes, no reason, the longest reason, a reason that
   // is not ASCII
   CHECK(refusalOf(4000, "") == "");
   CHECK(refusalOf(4999, "") == "");
   CHECK(refusalOf(4401, "invalid_token") == "");
   CHECK(refusalOf(4401, std::string(123, 'x')) == "");
   CHECK(refusalOf(4321,
                   "gr\xc3\xbc\xc3\x9f"
                   "e") == "");
}

TEST_CASE("close frame payload: each refusal in its own words")
{
   CHECK(refusalOf("") == noCode);
   CHECK(refusalOf("\x11") == noCode);

   // The codes on either side of a service's, and the ones a protocol
   // keeps for itself, the node's own among them
   CHECK(refusalOf(3999, "") == notService);
   CHECK(refusalOf(5000, "") == notService);
   CHECK(refusalOf(0, "") == notService);
   CHECK(refusalOf(1000, "") == notService);
   CHECK(refusalOf(1008, "too slow") == notService);
   CHECK(refusalOf(65535, "") == notService);

   // One byte too long, and what is not UTF-8: a byte that starts nothing,
   // a sequence cut short, a longer form of a short character, half of a
   // pair
   CHECK(refusalOf(4401, std::string(124, 'x')) == notText);
   CHECK(refusalOf(4401, "\xff\xfe") == notText);
   CHECK(refusalOf(4401, "\xe2\x82") == notText);
   CHECK(refusalOf(4401, "\xc0\x80") == notText);
   CHECK(refusalOf(4401, "\xed\xa0\x80") == notText);
}

TEST_CASE("close frame payload: the checks are made in the order length, code, reason")
{
   // A payload that breaks two rules is refused in the words of the
   // earlier one. A code that is not a service's with a reason that is too
   // long, and with one that is not UTF-8:
   CHECK(refusalOf(999, std::string(124, 'x')) == notService);
   CHECK(refusalOf(999, "\xff\xfe") == notService);
   // One byte is too short whatever code it would begin: 0x03 begins none
   // of a service's, 0x11 begins 4401
   CHECK(refusalOf("\x03") == noCode);
   CHECK(refusalOf("\x11") == noCode);
}
