#include <services/test/CheckerAsker.hpp>

#include <psibase/api.hpp>
#include <psibase/checker.hpp>
#include <psibase/dispatch.hpp>

using namespace psibase;
using namespace TestService;

namespace
{
   // The id as the number a call names code by: its 8 bytes, the first
   // the lowest
   AccountNumber numberOf(const CodeId& id)
   {
      std::uint64_t number = 0;
      for (std::size_t i = 0; i < id.size(); ++i)
         number |= std::uint64_t{id[i]} << (8 * i);
      return AccountNumber{number};
   }
}  // namespace

bool CheckerAsker::accepts(CodeId            id,
                           Checksum256       hash,
                           std::vector<char> key,
                           std::vector<char> proof)
{
   return checkerAccepts(id, hash, key, proof);
}

TwoAnswers CheckerAsker::acceptsTwice(CodeId            first,
                                      CodeId            second,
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

bool CheckerAsker::byCall(CodeId id)
{
   auto answer = call(getReceiver(), numberOf(id), MethodNumber{"verifySys"}, {},
                      CallFlags::runModeVerify);
   return answer == std::vector<char>{1};
}

bool CheckerAsker::byCallInto(CodeId id)
{
   char answer[8] = {};
   auto size      = callInto(getReceiver(), numberOf(id), MethodNumber{"verifySys"}, {},
                             CallFlags::runModeVerify, answer);
   return size == 1 && answer[0] == 1;
}

PSIBASE_DISPATCH(CheckerAsker)
