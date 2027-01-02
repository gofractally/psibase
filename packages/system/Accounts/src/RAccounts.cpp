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

#include <optional>
#include <string>
#include <string_view>
#include <utility>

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
      AccountNumber account;

      bool hasCode() const
      {
         auto code = Native::tables(KvMode::read).open<CodeTable>().get(account);
         return code && code->codeHash != Checksum256{};
      }
   };
   PSIO_REFLECT(AccountView,
                attr(accountNum, utf8),
                attr(authService, utf8),
                authSequence,
                txSequence,
                method(hasCode))

   struct FrozenView
   {
      std::string account;
      std::string authService;
   };
   PSIO_REFLECT(FrozenView, attr(account, utf8), attr(authService, utf8))

   namespace
   {
      // NO ANSWER ENDS FOR A MISSING ROW THAT A NAME IS MADE FROM. There
      // are two such rows, and a missing one would otherwise end every
      // list and page its account is in, for whoever asks:
      //
      // - the row of a sub-account's PRIMARY. The accounts service makes
      //   no sub-account without it and takes no row away, so no row it
      //   writes now is such a one; a row written before that rule can be;
      // - the row of an account's AUTH SERVICE, where its number is made
      //   from a hash. The accounts service asks for that row before it
      //   takes an auth service; a row written before it asked can name
      //   one that has none.
      //
      // That is said of those two rows and of no other. A key of the index
      // of names that has no row of its own, or another name than its
      // primary's row holds, still ends the page (`NameIndex::row`).
      //
      // WHAT IS ANSWERED THEN. An auth service whose name cannot be made
      // (it has no row, or it is a sub-account as below) is answered as
      // its number written out, wherever its account is answered. A
      // sub-account whose primary has no row:
      //
      // - in a list or page that holds its row, is answered as its number
      //   written out (`AccountNumber::str`). That is `#...+N` where the
      //   primary's number is made from a hash, which reads as no name,
      //   and `<primary>+N` where it is not, which reads as a name and is
      //   none: nobody registered it;
      // - asked for, is NOT FOUND, by whatever text: not by the text a
      //   list answered for it, and not by its `#` text (`lookup`,
      //   `accountNames`). The lists do not end for such a row; they do
      //   not make it an account that can be asked for.

      // The row of an account's primary account, which holds the name the
      // account's number is written with: the row itself for a primary
      // account. None where a sub-account's primary has no row.
      std::optional<Account> primaryOf(const AccountTable& rows, const Account& row)
      {
         if (!row.accountNum.subaccount())
            return row;
         return rows.get(row.accountNum.base());
      }

      // THE TEXT AN ACCOUNT IS ANSWERED AS, and asked for by: the name its
      // number is written with (services/system/Accounts.hpp,
      // numberedName), so `<primary>+N` for a sub-account, with a label or
      // without. A sub-account's label is no member of an answer here, and
      // nothing here is asked by one: `accounts.getSub` finds a
      // sub-account by its label. Where the primary has no row: the
      // number written out.
      std::string nameOf(const AccountTable& rows, const Account& row)
      {
         auto primary = primaryOf(rows, row);
         return primary ? numberedName(row, *primary) : row.accountNum.str();
      }

      // The name of an account that a row names (its auth service). Where
      // that account has no row: the number written out.
      std::string spelling(const AccountTable& rows, AccountNumber id)
      {
         if (!id.isHashed())
            return id.str();
         auto row = rows.get(id);
         return row ? nameOf(rows, *row) : id.str();
      }

      // A row as it is answered, under `name`
      AccountView present(const AccountTable& rows, const Account& row, std::string name)
      {
         if (row.txSequence > 0xffff'ffffu)
            abortMessage("the last transaction sequence of " + name +
                         " is above the 32 bits it is answered in");
         return {std::move(name), spelling(rows, row.authService), row.authSequence,
                 static_cast<std::uint32_t>(row.txSequence), row.accountNum};
      }

      class HeldAccounts
      {
         using Index = TableIndex<Account, AccountNumber>;
         AccountTable        rows;
         Index               index;
         KvIterator<Account> at;

         bool on() const { return at != index.end(); }
         bool held() const { return ((*at).state & Account::held) != 0; }
         bool forward()
         {
            while (on() && !held())
               ++at;
            return on();
         }

        public:
         explicit HeldAccounts(AccountTable table)
             : rows(std::move(table)), index(rows.getIndex<0>()), at(index.end())
         {
         }

         bool seek_first()
         {
            at = index.begin();
            return forward();
         }
         bool seek_last()
         {
            at = index.end();
            return prev();
         }
         bool seek_after(std::span<const char> key)
         {
            std::vector<char> next(key.begin(), key.end());
            next.push_back(0);
            at = index.lower_bound(KeyView{next});
            return forward();
         }
         bool seek_before(std::span<const char> key)
         {
            at = index.lower_bound(KeyView{key});
            return prev();
         }
         bool next()
         {
            ++at;
            return forward();
         }
         bool prev()
         {
            while (at != index.begin())
            {
               --at;
               if (held())
                  return true;
            }
            at = index.end();
            return false;
         }
         std::span<const char> key() const { return at.keyWithoutPrefix(); }
         FrozenView            row() const
         {
            auto account = *at;
            return {nameOf(rows, account), spelling(rows, account.authService)};
         }
      };

      std::optional<AccountView> lookup(const AccountTable& rows, std::string_view input)
      {
         if (input.empty() || !isAccountNumberText(input))
            return std::nullopt;
         auto row = rows.get(AccountNumber{input});
         if (!row)
            return std::nullopt;
         // The row the number of `input` names is the account asked for
         // where its name is `input` as it is written: a sub-account is
         // found by `<primary>+N`, with its primary's name as it was
         // registered. A sub-account whose primary has no row has no
         // such name, and is not found: by its `#` text neither.
         auto primary = primaryOf(rows, *row);
         if (!primary)
            return std::nullopt;
         auto name = numberedName(*row, *primary);
         if (!input.starts_with('#') && name != input)
            return std::nullopt;
         return present(rows, *row, std::move(name));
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
      // fetch precisely the rows needed for the requested page. A key
      // holds a primary account's name, and the number of a sub-account
      // after it: the name is held to the PRIMARY's row, for a
      // sub-account too, whose own row holds no such name. (A key with
      // no row, or with another name than the primary's row holds, is an
      // index that is not this table's: the page ends. A sub-account
      // whose primary has no row is answered as its number written out.)
      struct NameIndex : IndexView<Account, AccountNumber>
      {
         AccountTable rows;

         AccountView row(const iterator& it) const
         {
            auto [base, sub] = AccountIndex::decode(key(it));
            auto account = rows.get(AccountNumber{AccountNumber{base}, sub});
            check(account.has_value(), "invalid account name index");
            auto primary = primaryOf(rows, *account);
            if (!primary)
               return present(rows, *account, account->accountNum.str());
            check(primary->fullName == packAccountName(base), "invalid account name index");
            return present(rows, *account, numberedName(*account, *primary));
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
            // (none for an account that has no row, and for a
            // sub-account whose primary has none: it has no name)
            auto row     = rows.get(id);
            auto primary = row ? primaryOf(rows, *row) : std::nullopt;
            result.push_back(primary ? std::optional{numberedName(*row, *primary)}
                                     : std::nullopt);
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
         return psio::graphql::paginate(
             HeldAccounts{Accounts::Tables{Accounts::service}.open<AccountTable>()}, page, allRows);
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
