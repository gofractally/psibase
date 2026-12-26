#include <services/test/VerifyWithCall.hpp>

#include <psibase/dispatch.hpp>

using namespace psibase;
using namespace TestService;

bool VerifyWithCall::verifySys(Checksum256 transactionHash, Claim claim, std::vector<char> proof)
{
   if (!proof.empty())
   {
      auto nested = psio::from_pssz<std::vector<Action>>(proof);
      for (const auto& action : nested)
      {
         call(action);
      }
   }
   // Every action it was handed returned: accepted, as a verify service
   // says it.
   return true;
}

PSIBASE_DISPATCH(VerifyWithCall)
