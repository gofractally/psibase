#include <psibase/dispatch.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psibase/serveSimpleUI.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/RAuthDelegate.hpp>

using namespace psibase;
using namespace std;

namespace SystemService
{
   struct Query
   {
      /// Get the accounts that are owned by the specified account
      auto owned(AccountNumber account) const
      {
         return AuthDelegate::Tables{AuthDelegate::service}
             .open<AuthDelegateTable>()
             .getIndex<1>()
             .subindex<AccountNumber>(account);
      }

      /// Get the owner of the specified account
      auto owner(AccountNumber account) const
      {
         return AuthDelegate::Tables{AuthDelegate::service}
             .open<AuthDelegateTable>()
             .getIndex<0>()
             .get(account);
      }

      /// `owner` of each of `accounts` (at most 64), in the order asked:
      /// one read by key for each, none at the place of an account that
      /// has no row here.
      auto owners(std::vector<AccountNumber> accounts) const
      {
         check(accounts.size() <= 64, "at most 64 accounts in one query");
         std::vector<std::optional<AuthDelegateRecord>> result;
         result.reserve(accounts.size());
         for (auto account : accounts)
            result.push_back(owner(account));
         return result;
      }

      /// What `person` may do as `role`: "approve" when `person` owns it and
      /// the service still speaks for it, otherwise "none"
      /// (`AuthDelegate::mayAct`).
      std::string mayAct(AccountNumber role, AccountNumber person) const
      {
         return to<AuthDelegate>().mayAct(role, person) == 3 ? "approve" : "none";
      }

      /// The auth service of the owner of `account`; none: it has no owner.
      std::optional<AccountNumber> ownerAuth(AccountNumber account) const
      {
         auto owner = to<AuthDelegate>().getOwner(account);
         if (!owner || !to<Accounts>().exists(*owner))
            return std::nullopt;
         return to<Accounts>().getAuthOf(*owner);
      }
   };
   PSIO_REFLECT(Query,                        //
                method(owned, account),       //
                method(owner, account),       //
                method(owners, accounts),     //
                method(mayAct, role, person), //
                method(ownerAuth, account)    //
                                              //
   );

   std::optional<HttpReply> RAuthDelegate::serveSys(HttpRequest request)
   {
      if (auto result = serveGraphQL(request, Query{}))
         return result;

      if (auto result = serveSimpleUI<AuthDelegate, false>(request))
         return result;

      return std::nullopt;

   }  // serveSys
}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::RAuthDelegate)
