#include <services/local/XKeys.hpp>

#include <psibase/checker.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/verifier.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/Transact.hpp>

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
   // The claim's 8 bytes are the id of a checker's code
   // (doc/consensus/claims-build.md, 3.2 and 3.5), and no id is taken on the
   // caller's word: the node runs whatever stored code an id names, and
   // code that accepts everything is one upload away. It must be the id of
   // the code that a verifier the table allows for the key's type holds
   // NOW, by the chain's state as it is at this call (one read by key for
   // each allowed verifier). The words are those of the Rust services for
   // the same refusal.
   const CodeId id = claimedCodeId(claim);
   check(isCurrentChecker(id, claim.rawData), "Claim must name a verifier allowed for its key");
   // The caller holds the key: its signature of this very question, checked
   // by that code, which the node runs as it runs the code of a
   // transaction's claim. Only the code's `true` is a yes: its abort, no
   // value and every other value are a no.
   check(checkerAccepts(id, askDigest(action), claim.rawData, proof),
         "the claim's code did not accept the proof");
   // And the key is the account's, by the claim as it is (the id and the
   // key): an account whose auth service asks for no key is not the
   // caller's by that, and a key stored with another id is not this claim's
   auto authService = to<Accounts>().getAuthOf(action.sender);
   check(to<AuthInterface>(authService)
             .checkAuthSys(AuthInterface::readOnlyFlag, action.sender,
                           ServiceMethod{action.service, action.method}, std::vector<Claim>{claim},
                           std::nullopt),
         "the caller does not hold the keys of " + action.sender.str());
   return psibase::call(action);
}

PSIBASE_DISPATCH(XKeys)
