#include <services/test/VerifyMirror.hpp>

#include <psibase/dispatch.hpp>

#include <algorithm>

using namespace psibase;
using namespace TestService;

bool VerifyMirror::verifySys(Checksum256 transactionHash, Claim claim, std::vector<char> proof)
{
   check(!claim.rawData.empty(), "VerifyMirror: an empty claim proves nothing");
   check(proof.size() == claim.rawData.size() &&
             std::equal(proof.begin(), proof.end(), claim.rawData.rbegin()),
         "VerifyMirror: the proof is not the claim's bytes in reverse order");
   return true;
}

#ifndef PSIBASE_GENERATE_SCHEMA

// `verifySys` is dispatched as any service's action is. Every other action
// is accepted and does nothing (see the header: a test app's account runs
// this and still takes that app's own action).
extern "C" void called(AccountNumber sender,
                       AccountNumber receiver,
                       MethodNumber  method,
                       const char*   args,
                       std::uint32_t argsLen)
{
   psibase::EntryArguments given{args, argsLen};
   if (method == MethodNumber{"verifySys"})
      dispatch<VerifyMirror>(sender, receiver, method, given.bytes());
}
extern "C" void __wasm_call_ctors();
extern "C" void start(AccountNumber thisService)
{
   __wasm_call_ctors();
}

#else

PSIBASE_DISPATCH(VerifyMirror)

#endif
