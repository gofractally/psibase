#include "InviteStub.hpp"

#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>

using namespace psibase;
using namespace TestService;

void InviteStubRaw::hostStatement(AccountNumber,
                                  std::vector<std::uint8_t>,
                                  std::vector<std::uint8_t>)
{
   static constexpr char bytes[3] = {'\xff', '\xff', '\xff'};
   raw::setRetval(bytes, sizeof(bytes));
}

PSIBASE_DISPATCH(InviteStubRaw)
