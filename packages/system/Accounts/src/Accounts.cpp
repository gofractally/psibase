#include <services/system/Accounts.hpp>
#include <services/system/AccountIndex.hpp>

#include <psibase/AccountNumber.hpp>
#include <psibase/Table.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/Transact.hpp>

static constexpr bool        enable_print               = false;
static constexpr std::size_t MIN_ALLOWED_ACCOUNT_LENGTH = 4;

using namespace psibase;

namespace SystemService
{
   namespace
   {
      UniqueKvHandle openNameIndex()
      {
         auto prefix = tablePrefix(Accounts::service, AccountIndex::table);
         prefix.push_back(0);
         return proxyKvOpen(DbId::service, prefix, KvMode::readWrite);
      }

      // Called only after checking that the numeric ID is vacant. The
      // insert-only write also checks the spelling, even for an empty value.
      void reserveName(KvHandle names, std::span<const char> key)
      {
         check(kvPutRaw(names, key, {}, putInsertOnly).absent(), "account name already exists");
      }
   }

   void Accounts::init()
   {
      Tables tables{getReceiver()};
      auto   statusTable  = tables.open<AccountsStatusTable>();
      auto   statusIndex  = statusTable.getIndex<0>();
      auto   accountTable = tables.open<AccountTable>();

      if (statusIndex.get(std::tuple{}))
         return;

      uint32_t totalAccounts = 0;
      auto     codeTable     = Native::tables(KvMode::read).open<CodeTable>();
      auto     names         = openNameIndex();
      if constexpr (enable_print)
         writeConsole("initial accounts: ");
      for (auto code : codeTable.getIndex<0>())
      {
         if constexpr (enable_print)
         {
            writeConsole(code.codeNum.str());
            writeConsole(" ");
         }
         auto base = code.codeNum.base().str();
         check(isAccountName(base) && AccountNumber{base} == code.codeNum.base(),
               "genesis service requires a directly encoded account name");
         check(!accountTable.get(code.codeNum), "account already exists");
         reserveName(names, AccountIndex::key(base, code.codeNum.subaccount()));
         accountTable.put({
             .accountNum  = code.codeNum,
             .authService = AuthDelegate::service,
             .fullName    = packAccountName(base),
         });
         ++totalAccounts;
      }

      statusTable.put({.totalAccounts = totalAccounts});
   }

   namespace
   {
      std::vector<psibase::AccountNumber> preapprovedAccounts = {};
   }

   void Accounts::preapproveAcc(AccountNumber name)
   {
      if (name.subaccount())
      {
         if (getSender() != name.base())
         {
            abortMessage(std::format("subaccount {} can only be created by {}", name.str(),
                                     name.base().str()));
         }
      }
      // A hashed number does not show its spelling: the name market
      // refuses a reserved spelling before it approves the number.
      else if (name.str().starts_with("x-"))
      {
         check(getSender() == getReceiver(),
               "The 'x-' account prefix is reserved for infrastructure providers");
      }
      else
      {
         // `branding` approves the one name the network gives itself (its
         // `setNetworkName`, which only the network's own authority can
         // send): that name is not bought.
         check(getSender() == getReceiver() || getSender() == AccountNumber("namemarket") ||
                   getSender() == AccountNumber("branding"),
               "unauthorized");
      }

      preapprovedAccounts.push_back(name);
   }

   bool Accounts::newAccount(AccountNumber name, AccountNumber authService, NewAccountMode mode)
   {
      auto base = name.base().str();
      if (name.isHashed() && name.subaccount())
      {
         auto parent = getAccount(name.base());
         check(parent.has_value(), "unknown primary account");
         base = unpackAccountName(parent->fullName);
      }
      return createAccount(name, authService, mode, std::move(base));
   }

   bool Accounts::newNamed(std::string name, AccountNumber authService, NewAccountMode mode)
   {
      check(isAccountName(name), "invalid account name");
      auto id = AccountNumber{name};
      return createAccount(id, authService, mode, std::move(name));
   }

   bool Accounts::createAccount(AccountNumber name, AccountNumber authService, NewAccountMode mode,
                                std::string strName)
   {
      check(mode == NewAccountMode::requireNew || mode == NewAccountMode::matchExisting ||
                mode == NewAccountMode::keepExisting,
            "invalid mode");

      Tables tables{getReceiver()};
      auto   statusTable  = tables.open<AccountsStatusTable>();
      auto   statusIndex  = statusTable.getIndex<0>();
      auto   accountTable = tables.open<AccountTable>();
      auto   accountIndex = accountTable.getIndex<0>();

      auto status = statusIndex.get(std::tuple{});
      check(status.has_value(), "not started");

      auto fullName = packAccountName(strName);
      check(fullName && AccountNumber{strName} == name.base(), "invalid account name");
      if (enable_print)
      {
         writeConsole("new acc: ");
         writeConsole(strName);
         writeConsole("auth srv: ");
         writeConsole(authService.str());
      }

      if (!std::ranges::contains(preapprovedAccounts, name))
      {
         if (name.subaccount())
         {
            check(getSender() == name.base(),
                  "Subaccounts can only be created by the primary account");
         }
         else if (getSender() != service)
         {
            check(!strName.starts_with("x-"),
                  "The 'x-' account prefix is reserved for infrastructure providers");
            // Keep in step with psibase::services::accounts::is_free_account_name
            // (rust/psibase/src/services/accounts.rs), the statement of the
            // rule that the name market sells by.
            check(strName.length() >= MIN_ALLOWED_ACCOUNT_LENGTH &&
                      strName.find_first_of("0123456789") != strName.npos,
                  "a free account name has at least " +
                      std::to_string(MIN_ALLOWED_ACCOUNT_LENGTH) + " characters and a digit: " +
                      strName + " is sold at the name market");
         }
      }

      auto names = openNameIndex();
      auto key   = AccountIndex::key(strName, name.subaccount());
      if (auto existing = accountIndex.get(name))
      {
         check(existing->accountNum == name && existing->fullName == fullName,
               "account number collision");
         check(kvGetSizeRaw(names, key) == 0, "invalid account name index");
         if (mode == NewAccountMode::requireNew ||
             mode == NewAccountMode::matchExisting && existing->authService != authService)
            abortMessage("account already exists");
         return false;
      }
      check(accountIndex.get(authService) != std::nullopt, "unknown auth service");
      reserveName(names, key);

      Account account{
          .accountNum   = name,
          .authService  = authService,
          .authSequence = 0,
          .txSequence   = 0,
          .fullName     = fullName,
      };
      accountTable.put(account);

      ++status->totalAccounts;
      statusTable.put(*status);
      return true;
   }

   void Accounts::assignAuth(AccountNumber name, AccountNumber authService)
   {
      auto accountTable = open<AccountTable>();
      auto account      = accountTable.getIndex<0>().get(name);
      check(account.has_value(), "account " + name.str() + " does not exist");

      to<AuthInterface>(authService).canAuthUserSys(name);

      account->authService = authService;
      ++account->authSequence;
      accountTable.put(*account);
   }

   void Accounts::setAuthServ(psibase::AccountNumber authService)
   {
      assignAuth(getSender(), authService);
   }

   std::optional<Account> Accounts::getAccount(AccountNumber name)
   {
      Tables tables{getReceiver(), KvMode::read};
      auto   accountTable = tables.open<AccountTable>();
      auto   accountIndex = accountTable.getIndex<0>();
      return accountIndex.get(name);
   }

   psibase::AccountNumber Accounts::getAuthOf(psibase::AccountNumber account)
   {
      auto accountRow = getAccount(account);
      check(accountRow.has_value(), "account " + account.str() + " does not exist");
      return accountRow->authService;
   }

   psibase::AccountNumber Accounts::useTxSeq(psibase::AccountNumber account,
                                             std::uint32_t          sequence)
   {
      check(getSender() == Transact::service, "only transact may use a transaction sequence");
      auto accountTable = open<AccountTable>();
      auto accountRow   = accountTable.getIndex<0>().get(account);
      check(accountRow.has_value(), "account " + account.str() + " does not exist");
      if (sequence <= accountRow->txSequence)
         abortMessage(txSequenceUsed(account, sequence, accountRow->txSequence));
      accountRow->txSequence = sequence;
      accountTable.put(*accountRow);
      return accountRow->authService;
   }

   void Accounts::incAuthSeq(psibase::AccountNumber name)
   {
      auto accountTable = open<AccountTable>();
      auto accountRow   = accountTable.getIndex<0>().get(name);
      if (accountRow && accountRow->authService == getSender())
      {
         ++accountRow->authSequence;
         accountTable.put(*accountRow);
      }
   }

   bool Accounts::exists(AccountNumber name)
   {
      return getAccount(name) != std::nullopt;
   }

   void Accounts::freeze(std::vector<AccountNumber> accounts, std::optional<std::string> memo)
   {
      check(getSender() == service, "unauthorized");
      auto frozen = open<FrozenTable>();
      auto rows   = open<AccountTable>();
      for (auto account : accounts)
      {
         AccountNumber previous;
         {
            auto row = rows.getIndex<0>().get(account);
            check(row.has_value(), "account " + account.str() + " does not exist");
            previous = row->authService;
         }
         if (!frozen.get(account))
         {
            frozen.put(FrozenAccount{.account = account, .authService = previous});
            assignAuth(account, authNoneService);
            emit().history().froze(account, memo);
         }
      }
   }

   void Accounts::unfreeze(std::vector<AccountNumber> accounts, std::optional<std::string> memo)
   {
      check(getSender() == service, "unauthorized");
      auto frozen = open<FrozenTable>();
      for (auto account : accounts)
      {
         if (auto saved = frozen.get(account))
         {
            assignAuth(account, saved->authService);
            frozen.remove(*saved);
            emit().history().unfroze(account, memo);
         }
      }
   }

}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::Accounts)
