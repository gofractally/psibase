#include <services/test/CheckerStub.hpp>

#include <psibase/api.hpp>
#include <psibase/check.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/serviceEntry.hpp>

using namespace psibase;
using namespace TestService;

namespace
{
   // The arguments of `verifyPop`, as an action's data
   struct PopArgs
   {
      AccountNumber     account;
      std::vector<char> key;
      std::vector<char> proof;
      PSIO_REFLECT(PopArgs, account, key, proof)
   };

   // Set where this instance is entered by its own call
   // (`answersWhereNamed`)
   bool entered = false;

   // See the header: the proof names the answer.
   void answer(const std::vector<char>& proof)
   {
      static constexpr char no[1]          = {0};
      static constexpr char yes[1]         = {1};
      static constexpr char two[1]         = {2};
      static constexpr char yesAndMore[2]  = {1, 0};
      if (proof.size() != 1)
         return raw::setRetval(no, 1);
      switch (proof[0])
      {
         case CheckerStub::answersTrue:
            return raw::setRetval(yes, 1);
         case CheckerStub::answersTwo:
            return raw::setRetval(two, 1);
         case CheckerStub::answersTrueAndMore:
            return raw::setRetval(yesAndMore, 2);
         case CheckerStub::answersNothing:
            return;
         case CheckerStub::abortsWithTrue:
            raw::abortMessage(yes, 1);
         case CheckerStub::abortsWithText:
            abortMessage(CheckerStub::refusal);
         default:
            return raw::setRetval(no, 1);
      }
   }
}  // namespace

// Written by hand, as the checkers' own entries are: the answers here are
// bytes that no action declared as returning `bool` can be made to return.
extern "C" void called(AccountNumber sender,
                       AccountNumber receiver,
                       MethodNumber  method,
                       const char*   args,
                       std::uint32_t argsLen)
{
   psibase::EntryArguments given{args, argsLen};
   if (method == MethodNumber{"verifySys"})
   {
      const auto asked = psio::from_pssz<VerifyArgs>(given.bytes());
      if (asked.proof.size() == 1 && asked.proof[0] == CheckerStub::answersWhereNamed)
      {
         // By the claim: the code its `verifier` names is called, as verify
         // code calls code (an action by hash with sender 0, formed in the
         // library's one place; no flags), and only this code's own
         // instance sets the mark. The callee's answer is not looked at.
         static constexpr char yes[1] = {1};
         entered                      = false;
         const auto action = actionByHash(asked.claim.verifier, CheckerStub::mark, {});
         char       unused[8] = {};
         const auto told =
             raw::call(action.sender.value, action.service.value, action.method.value,
                       action.rawData.data(), static_cast<std::uint32_t>(action.rawData.size()),
                       CallFlags::none, unused, sizeof(unused));
         // A NEGATIVE NUMBER: the code that was called aborted (other code
         // has no method `mark`), and this code is told of it. Code that
         // is told of an abort aborts in its turn: one that went on would
         // have the node end the whole run, the asking service's with it
         // (doc/consensus/claims-build.md, "a service went on after it was
         // told of an abort"). So whoever asked is told of an abort too,
         // and reads no yes.
         check(told >= 0, "CheckerStub: the code the claim names aborted");
         if (entered)
            raw::setRetval(yes, 1);
         return;
      }
      answer(asked.proof);
   }
   else if (method == CheckerStub::mark)
      entered = true;
   else if (method == MethodNumber{"verifyPop"})
      answer(psio::from_pssz<PopArgs>(given.bytes()).proof);
   else
      check(false, "Unknown action");
}

extern "C" void __wasm_call_ctors();
extern "C" void start(AccountNumber thisService)
{
   __wasm_call_ctors();
}
