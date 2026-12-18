#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>

// A service that asks Accounts, as itself, to change who owns it and who
// manages it: what the code of an account can try
// (gofractally/psibase#2593).
struct OwnerProbe : psibase::Service
{
   static constexpr auto service = psibase::AccountNumber{"ownerprobe"};
   void offer(psibase::AccountNumber to);
   void withdraw();
   void replace(psibase::AccountNumber authService);
   void ownAuth(psibase::AccountNumber authService);
};
PSIO_REFLECT(OwnerProbe,
             method(offer, to),
             method(withdraw),
             method(replace, authService),
             method(ownAuth, authService))
