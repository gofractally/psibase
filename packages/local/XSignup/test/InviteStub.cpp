#include "InviteStub.hpp"

#include <algorithm>
#include <psibase/api.hpp>
#include <psibase/check.hpp>
#include <psibase/crypto.hpp>
#include <psibase/dispatch.hpp>

using namespace psibase;
using namespace TestService;

InviteStub::DeclaredAnswer InviteStub::hostStatement(AccountNumber             child,
                                                     std::vector<std::uint8_t> issuerKey,
                                                     std::vector<std::uint8_t> temporaryKey)
{
   PSIBASE_SUBJECTIVE_TX
   {
      auto table = Subjective{}.open<InviteStubCallsTable>();
      auto calls = table.get({}).value_or(InviteStubCalls{});
      ++calls.made;
      table.put(calls);
   }
   const auto marker = temporaryKey.size() > 1 ? temporaryKey[1] : std::uint8_t{0};
   check(marker != aborts, "InviteStub: refused");
   DeclaredAnswer answer;
   if (marker == refuses)
   {
      answer.refused = refusedAs;
      return answer;
   }
   const std::size_t filler = marker == isLong ? longBy : marker == tooLong ? tooLongBy : 0;
   if (marker != isEmpty)
      answer.statement = psio::to_pssz(
          InviteStubAsked{child, std::move(issuerKey), std::move(temporaryKey),
                          std::vector<std::uint8_t>(filler, std::uint8_t{0x5a})});
   std::vector<char> hashed(digestTag.begin(), digestTag.end());
   hashed.insert(hashed.end(), answer.statement.begin(), answer.statement.end());
   const auto digest = sha256(hashed.data(), hashed.size());
   std::copy(digest.begin(), digest.end(), answer.digest.begin());
   if (marker == refusesFilled)
      answer.refused = refusedAs;
   return answer;
}

PSIBASE_DISPATCH(InviteStub)
