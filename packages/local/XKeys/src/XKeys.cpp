#include <services/local/XKeys.hpp>

#include <psibase/dispatch.hpp>
#include <psibase/verifier.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/Transact.hpp>
#include <services/system/VerifyR1.hpp>

using namespace psibase;
using namespace LocalService;
using namespace SystemService;

namespace
{
   bool isLocal(AccountNumber sender)
   {
      PSIBASE_SUBJECTIVE_TX
      {
         return Native::subjective(KvMode::read).open<CodeTable>().get(sender).has_value();
      }
      __builtin_unreachable();
   }
}  // namespace

std::vector<char> XKeys::askAs(psibase::Action action, psibase::Claim claim, std::vector<char> proof)
{
   auto sender = getSender();
   check(isLocal(sender), "only a service of this node asks as an account");
   // The caller holds the key: its signature of this very question, checked
   // by the verifier the chain itself would use for the key. The verifier
   // answers `true`, and nothing else is taken for it
   // (doc/consensus/claims-build.md, 3.3).
   check(claim.service == requireVerifierFor(claim.rawData), "unsupported public key");
   check(Actor<VerifyR1>{getReceiver(), claim.service}.verifySys(askDigest(action), claim,
                                                                std::move(proof)),
         "the claim's code did not accept the proof");
   // And the key is the account's: an account whose auth service asks for
   // no key is not the caller's by that
   auto authService = to<Accounts>().getAuthOf(action.sender);
   check(to<AuthInterface>(authService)
             .checkAuthSys(AuthInterface::readOnlyFlag, action.sender,
                           ServiceMethod{action.service, action.method}, std::vector<Claim>{claim}),
         "the caller does not hold the keys of " + action.sender.str());
   return psibase::call(action);
}

PSIBASE_DISPATCH(XKeys)
