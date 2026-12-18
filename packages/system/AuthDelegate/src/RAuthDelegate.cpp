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
   /// An account of `owned`: its row, and which of its slots auth-delg
   /// holds now.
   struct OwnedAccount
   {
      AccountNumber account;
      AccountNumber owner;
      /// "manager": auth-delg is the account's manager, and it set
      /// another owner. "owner": auth-delg is in its owner row, and
      /// another service is its manager. "both": auth-delg is its manager
      /// and its owner (it set no other owner, or set auth-delg as both).
      /// "none": neither; `owner` no longer speaks for the account.
      std::string slots;
   };
   PSIO_REFLECT(OwnedAccount, account, owner, slots)

   namespace
   {
      // The most accounts of one page of `owned`: two reads of the
      // accounts service for each
      constexpr std::size_t maxOwnedPage = 64;

      OwnedAccount ownedAccount(AuthDelegateRecord row)
      {
         bool manager = false;
         bool owner   = false;
         if (auto account = to<Accounts>().getAccount(row.account))
         {
            manager       = account->authService == AuthDelegate::service;
            auto ownerRow = to<Accounts>().getOwnerRow(row.account);
            owner         = ownerRow ? *ownerRow == AuthDelegate::service : manager;
         }
         return OwnedAccount{row.account, row.owner,
                             manager && owner ? "both"
                             : manager        ? "manager"
                             : owner          ? "owner"
                                              : "none"};
      }
   }  // namespace

   struct Query
   {
      /// The accounts whose row here names `account` as their owner, in
      /// order of name: read through the table's index by (owner,
      /// account), a page at a time (at most 64 to a page). A row stays
      /// when its account moves a slot to another auth service, so each
      /// account is shown with the slots this service holds for it NOW
      /// (`slots`), from the accounts service's two rows of it, read by
      /// key: "none" is an account `account` owned and no longer speaks
      /// for.
      ///
      /// THIS IS AUTH-DELG'S OWN TRUTH: its rows. What a page shows a
      /// person of the accounts they may act as, through whichever auth
      /// service, is the roles registry's (`roles+1`: `rolesOf`,
      /// `actorsOf`), to which this service publishes each owner.
      auto owned(AccountNumber                           account,
                 psio::graphql::key_range<AccountNumber> range,
                 psio::graphql::page_args                page) const
      {
         return psio::graphql::paginate(
             psio::graphql::transform(IndexView{AuthDelegate::Tables{AuthDelegate::service}
                                                    .open<AuthDelegateTable>()
                                                    .getIndex<1>()
                                                    .subindex<AccountNumber>(account)},
                                      [](psio::shared_pssz<AuthDelegateRecord> row)
                                      { return ownedAccount(row.unpack()); }),
             range, page, psio::graphql::page_limits{maxOwnedPage});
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
                method(owned, account, range, page),  //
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
