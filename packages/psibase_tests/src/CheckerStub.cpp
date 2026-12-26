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
         // By the claim: `receiver` is what this code was entered as.
         static constexpr char yes[1] = {1};
         if (asked.claim.service == receiver)
            raw::setRetval(yes, 1);
         return;
      }
      answer(asked.proof);
   }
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
