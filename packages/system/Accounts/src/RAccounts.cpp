#include "services/system/RAccounts.hpp"

#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psibase/serveSimpleUI.hpp>
#include <psibase/serveSite.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/HttpServer.hpp>

#include <string>
#include <string_view>

static constexpr bool enable_print = false;

using namespace psibase;

namespace
{
   struct AccountPrefixBounds
   {
      bool                         matchNone = false;
      std::optional<AccountNumber> ge;
      std::optional<AccountNumber> lt;
   };

   AccountPrefixBounds accountPrefixBounds(std::string_view prefix)
   {
      if (prefix.empty())
         return {};

      std::string lower{prefix};
      if (lower.back() == '-')
         lower.push_back('0');
      AccountNumber lowerNum{lower};
      if (lowerNum.str() != lower || lowerNum.subaccount() != 0)
         return {.matchNone = true};

      std::string upper{prefix};
      upper.resize(10, 'z');
      AccountNumber upperNum{upper};
      upperNum.value += 256;
      return {.ge = lowerNum, .lt = upperNum};
   }
}  // namespace

namespace SystemService
{
   // The most accounts one list query answers
   constexpr std::size_t maxListed = 64;

   struct AccountsQuery
   {
      auto getAccount(AccountNumber accountName) const
      {
         Accounts::Tables tables{Accounts::service};
         return tables.open<AccountTable>().get(accountName);
      }

      auto getAccounts(std::vector<AccountNumber> accountNames) const
      {
         std::vector<std::optional<Account>> result;
         for (auto account : accountNames)
         {
            Accounts::Tables tables{Accounts::service};
            result.push_back(tables.open<AccountTable>().get(account));
         }
         return result;
      }

      /// The owner row of the account: the auth service it names. None:
      /// the account has no owner row (its manager is its owner), or
      /// there is no such account. One read by key. It is what the UI
      /// event `OwnerSet` reports.
      auto getOwner(AccountNumber accountName) const -> std::optional<AccountNumber>
      {
         auto row = Accounts::Tables{Accounts::service}.open<OwnerTable>().get(accountName);
         if (!row)
            return std::nullopt;
         return row->authService;
      }

      /// `getOwner` of each of `accountNames` (at most 64), in the order
      /// asked: one read by key for each, none at the place of an account
      /// with no owner row.
      auto getOwners(std::vector<AccountNumber> accountNames) const
      {
         check(accountNames.size() <= maxListed, "at most 64 accounts in one query");
         std::vector<std::optional<AccountNumber>> result;
         result.reserve(accountNames.size());
         for (auto account : accountNames)
            result.push_back(getOwner(account));
         return result;
      }

      auto accountsByPre(std::string prefix, psio::graphql::page_args page) const
      {
         auto                                   bounds = accountPrefixBounds(prefix);
         psio::graphql::key_range<AccountNumber> range{.ge = bounds.ge, .lt = bounds.lt};
         // No account matches: an empty range
         if (bounds.matchNone)
            range = {.ge = AccountNumber{}, .lt = AccountNumber{}};
         return psio::graphql::paginate(
             IndexView{Accounts::Tables{Accounts::service}.open<AccountTable>().getIndex<0>()},
             range, page, allRows);
      }

      auto frozenAccounts(psio::graphql::page_args page) const
      {
         return psio::graphql::paginate(
             IndexView{Accounts::Tables{Accounts::service}.open<FrozenTable>().getIndex<0>()}, page,
             allRows);
      }
   };
   PSIO_REFLECT(AccountsQuery,
                method(getAccount, accountName),
                method(getAccounts, accountNames),
                method(getOwner, accountName),
                method(getOwners, accountNames),
                method(accountsByPre, prefix, page),
                method(frozenAccounts, page))
   PSIO_TYPE_ATTRS(AccountsQuery, psio::graphql::name_as{"Query"})

   std::optional<HttpReply> RAccounts::serveSys(HttpRequest request)
   {
      if (auto result = psibase::serveSimpleUI<Accounts, false>(request))
         return result;
      if (auto result = psibase::serveGraphQL(request, AccountsQuery{}))
         return result;
      // The account's page is single-page (`_spa`): a path such as
      // `/<account>/<tab>` is the page. It is kept in Files, in the folder
      // `site` of this account's files (packages/user/Ipfs/SITES.md).
      if (auto result = psibase::serveSite(request, "site"))
         return result;
      return std::nullopt;
   }  // serveSys

}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::RAccounts)
