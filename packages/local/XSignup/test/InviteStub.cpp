#include "InviteStub.hpp"

#include <algorithm>
#include <psibase/api.hpp>
#include <psibase/check.hpp>
#include <psibase/crypto.hpp>
#include <psibase/dispatch.hpp>
#include <services/local/XSignupAsksInvite.hpp>

using namespace psibase;
using namespace TestService;

void InviteStub::hostStatement(AccountNumber             child,
                               std::vector<std::uint8_t> issuerKey,
                               std::vector<std::uint8_t> temporaryKey)
{
   const auto marker = temporaryKey.size() > 1 ? temporaryKey[1] : std::uint8_t{0};
   check(marker != aborts, "InviteStub: refused");
   if (marker == noRecord)
   {
      static constexpr char bytes[3] = {'\xff', '\xff', '\xff'};
      return raw::setRetval(bytes, sizeof(bytes));
   }
   LocalService::AsksInvite::HostStatement answer;
   answer.statement = psio::to_pssz(InviteStubAsked{
       child, std::move(issuerKey), std::move(temporaryKey),
       std::vector<std::uint8_t>(marker == isLong ? longBy : 0, std::uint8_t{0x5a})});
   std::vector<char> hashed(digestTag.begin(), digestTag.end());
   hashed.insert(hashed.end(), answer.statement.begin(), answer.statement.end());
   const auto digest = sha256(hashed.data(), hashed.size());
   std::copy(digest.begin(), digest.end(), answer.digest.begin());
   setRetval(answer);
}

PSIBASE_DISPATCH(InviteStub)
