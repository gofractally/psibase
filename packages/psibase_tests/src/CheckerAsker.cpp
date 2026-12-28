#include <services/test/CheckerAsker.hpp>

#include <psibase/api.hpp>
#include <psibase/checker.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/serviceEntry.hpp>

using namespace psibase;
using namespace TestService;

namespace
{
   // The action that names `code` by its hash and hands it no arguments:
   // `service` 0 and the 32 bytes as its data, formed in the library's one
   // place.
   Action byHash(const Checksum256& code)
   {
      return actionByHash(code, MethodNumber{"verifySys"}, {});
   }
}  // namespace

bool CheckerAsker::accepts(Checksum256       code,
                           Checksum256       hash,
                           std::vector<char> key,
                           std::vector<char> proof)
{
   return checkerAccepts(code, hash, key, proof);
}

bool CheckerAsker::acceptsNaming(Checksum256       code,
                                 Checksum256       named,
                                 Checksum256       hash,
                                 std::vector<char> key,
                                 std::vector<char> proof)
{
   // As `checkerAccepts` asks (service/src/callInto.cpp), but for the
   // claim: it names `named`, whatever code is asked.
   const auto action = actionByHash(
       code, MethodNumber{"verifySys"},
       psio::to_pssz(VerifyArgs{hash, Claim{named, std::move(key)}, std::move(proof)}));
   char       answer[1] = {0};
   const auto size      = raw::call(getReceiver().value, action.service.value,
                                    action.method.value, action.rawData.data(),
                                    static_cast<std::uint32_t>(action.rawData.size()),
                                    CallFlags::runModeVerify, answer, sizeof(answer));
   return size == 1 && answer[0] == 1;
}

TwoAnswers CheckerAsker::acceptsTwice(Checksum256       first,
                                      Checksum256       second,
                                      Checksum256       hash,
                                      std::vector<char> key,
                                      std::vector<char> firstProof,
                                      std::vector<char> secondProof)
{
   TwoAnswers answers;
   answers.first  = checkerAccepts(first, hash, key, firstProof);
   answers.second = checkerAccepts(second, hash, key, secondProof);
   return answers;
}

bool CheckerAsker::byCall(Checksum256 code)
{
   const auto action = byHash(code);
   auto answer = call(getReceiver(), action.service, action.method, action.rawData,
                      CallFlags::runModeVerify);
   return answer == std::vector<char>{1};
}

bool CheckerAsker::byCallInto(Checksum256 code)
{
   const auto action    = byHash(code);
   char       answer[8] = {};
   auto       size      = callInto(getReceiver(), action.service, action.method, action.rawData,
                                   CallFlags::runModeVerify, answer);
   return size == 1 && answer[0] == 1;
}

PSIBASE_DISPATCH(CheckerAsker)
