#include "services/system/RAccounts.hpp"

#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psibase/servePql.hpp>
#include <psibase/serveSimpleUI.hpp>
#include <psibase/serveSite.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AccountIndex.hpp>
#include <services/system/HttpServer.hpp>

#include <string>
#include <string_view>

using namespace psibase;

namespace SystemService
{
   // A query returns registered spellings. The consensus row and its fixed
   // width representation never need to cross the browser boundary.
   struct AccountView
   {
      std::string   accountNum;
      std::string   authService;
      std::uint64_t authSequence;
      std::uint32_t txSequence;
   };
   PSIO_REFLECT(AccountView, attr(accountNum, utf8), attr(authService, utf8), authSequence, txSequence)

   struct FrozenView
   {
      std::string account;
      std::string authService;
   };
   PSIO_REFLECT(FrozenView, attr(account, utf8), attr(authService, utf8))

   namespace
   {
      std::string spelling(const AccountTable& rows, AccountNumber id)
      {
         if (!id.isHashed())
            return id.str();
         auto row = rows.get(id);
         check(row.has_value(), "missing account");
         return row->displayName();
      }

      AccountView present(const AccountTable& rows, const Account& row)
      {
         return {row.displayName(), spelling(rows, row.authService), row.authSequence, row.txSequence};
      }

      struct FrozenIndex : IndexView<FrozenAccount, AccountNumber>
      {
         AccountTable rows;

         FrozenView row(const iterator& it) const
         {
            auto saved = *it;
            return {spelling(rows, saved.account), spelling(rows, saved.authService)};
         }
      };

      std::optional<AccountView> lookup(const AccountTable& rows, std::string_view input)
      {
         if (input.empty() || !isAccountNumberText(input))
            return std::nullopt;
         auto row = rows.get(AccountNumber{input});
         if (!row || (!input.starts_with('#') && row->displayName() != input))
            return std::nullopt;
         return present(rows, *row);
      }

      psio::graphql::key_bounds accountPrefixBounds(std::string_view prefix)
      {
         if (prefix.empty())
            return {};
         // A trailing hyphen is legal in a prefix if a digit can still follow.
         if (!isAccountName(prefix) &&
             !(prefix.size() < 24 && prefix.ends_with('-') && isAccountName(std::string(prefix) + "0")))
            return {.none = true};
         return {.lower = AccountIndex::key(prefix),
                 .upper = AccountIndex::upper(prefix),
                 .has_lower = true,
                 .has_upper = true};
      }

      // Cursors and bounds are on packed spelling keys. Values are empty:
      // fetch precisely the primary rows needed for the requested page.
      struct NameIndex : IndexView<Account, AccountNumber>
      {
         AccountTable rows;

         AccountView row(const iterator& it) const
         {
            auto [base, sub] = AccountIndex::decode(key(it));
            auto account = rows.get(AccountNumber{AccountNumber{base}, sub});
            check(account && account->fullName == packAccountName(base), "invalid account name index");
            return present(rows, *account);
         }
      };
   }

   struct AccountsQuery
   {
      auto getAccount(std::string accountName) const
      {
         return lookup(Accounts::Tables{Accounts::service}.open<AccountTable>(), accountName);
      }

      auto getAccounts(std::vector<std::string> accountNames) const
      {
         auto rows = Accounts::Tables{Accounts::service}.open<AccountTable>();
         std::vector<std::optional<AccountView>> result;
         result.reserve(accountNames.size());
         for (const auto& name : accountNames)
            result.push_back(lookup(rows, name));
         return result;
      }

      auto accountNames(std::vector<AccountNumber> accountNames) const
      {
         check(accountNames.size() <= 64, "at most 64 account names per request");
         auto rows = Accounts::Tables{Accounts::service}.open<AccountTable>();
         std::vector<std::optional<std::string>> result;
         result.reserve(accountNames.size());
         for (auto id : accountNames)
         {
            auto row = rows.get(id);
            result.push_back(row ? std::optional{row->displayName()} : std::nullopt);
         }
         return result;
      }

      auto accountsByPre(std::string prefix, psio::graphql::page_args page) const
      {
         // Restrict the handle itself to the accounts prefix. Opening the
         // whole service database and filtering later is forbidden by Db.
         auto names = proxyKvOpen(DbId::service, tablePrefix(Accounts::service, AccountIndex::table),
                                  KvMode::read);
         NameIndex index{{TableIndex<Account, AccountNumber>{names, {0}, false}},
                         Accounts::Tables{Accounts::service}.open<AccountTable>()};
         return psio::graphql::paginate(index, accountPrefixBounds(prefix), page,
                                        psio::graphql::page_limits{100});
      }

      auto frozenAccounts(psio::graphql::page_args page) const
      {
         auto tables = Accounts::Tables{Accounts::service};
         FrozenIndex index{{tables.open<FrozenTable>().getIndex<0>()}, tables.open<AccountTable>()};
         return psio::graphql::paginate(index, page, allRows);
      }
   };
   PSIO_REFLECT(AccountsQuery,
                method(getAccount, accountName),
                method(getAccounts, accountNames),
                method(accountNames, accountNames),
                method(accountsByPre, prefix, page),
                method(frozenAccounts, page))
   PSIO_TYPE_ATTRS(AccountsQuery, psio::graphql::name_as{"Query"})

   std::optional<HttpReply> RAccounts::serveSys(HttpRequest request)
   {
      if (auto result = psibase::serveSimpleUI<Accounts, false>(request))
         return result;
      if (auto result = psibase::servePql(request, AccountsQuery{}))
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
