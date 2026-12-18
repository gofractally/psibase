#include "OwnerProbe.hpp"

#include <psibase/dispatch.hpp>
#include <services/system/Accounts.hpp>

using namespace psibase;
using SystemService::Accounts;

void OwnerProbe::offer(AccountNumber to)
{
   psibase::to<Accounts>().offerOwner(getReceiver(), to);
}
void OwnerProbe::withdraw()
{
   psibase::to<Accounts>().withdrawOffer(getReceiver());
}
void OwnerProbe::replace(AccountNumber authService)
{
   psibase::to<Accounts>().setManagerOf(getReceiver(), authService);
}
void OwnerProbe::ownAuth(AccountNumber authService)
{
   psibase::to<Accounts>().setAuthServ(authService);
}

PSIBASE_REFLECT_TABLES(OwnerProbe)
PSIBASE_DISPATCH(OwnerProbe)
