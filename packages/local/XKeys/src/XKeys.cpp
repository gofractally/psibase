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
   // The claim's 32 bytes are the hash of a checker's code
   // (doc/consensus/claims-build.md, H.2 and 3.5), and no hash is taken on
   // the caller's word: the node runs whatever stored code a hash names,
   // and code that accepts everything is one upload away. It must be the
   // hash of the code that a verifier the table allows for the key's type
   // holds NOW, by the chain's state as it is at this call (one read by key
   // for each allowed verifier). The words are those of the Rust services
   // for the same refusal.
   const Checksum256& hash = claim.verifier;
   check(isCurrentChecker(hash, claim.rawData), "Claim must name a verifier allowed for its key");
   // The caller holds the key: its signature of this very question, checked
   // by that code, which the node runs as it runs the code of a
   // transaction's claim. Only the code's `true` is a yes: its abort, no
   // value and every other value are a no.
   check(checkerAccepts(hash, askDigest(action), claim.rawData, proof),
         "the claim's code did not accept the proof");
   // And the key is the account's, by the claim as it is (the hash and the
   // key): a key stored with another hash is not this claim's. THE
   // QUESTION IS A GATEWAY'S, WITH NOBODY SIGNED IN: it is the node's own
   // road that asks, and no sign-in of the account stands behind it. So an
   // account that is left to its host (auth-any, with host data) is not
   // the caller's by any key: its auth service says no. An open account
   // asks for nothing, here as at every door, and is asked as. An auth
   // service that goes by keys does not read the bit.
   auto authService = to<Accounts>().getAuthOf(action.sender);
   check(to<AuthInterface>(authService)
             .checkAuthSys(AuthInterface::readOnlyFlag | AuthInterface::gatewayFlag, action.sender,
                           ServiceMethod{action.service, action.method}, std::vector<Claim>{claim},
                           std::nullopt),
         "the caller does not hold the keys of " + action.sender.str());
   return psibase::call(action);
}

PSIBASE_DISPATCH(XKeys)
