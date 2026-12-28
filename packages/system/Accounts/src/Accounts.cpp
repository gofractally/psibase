#include <services/system/Accounts.hpp>
#include <services/system/AccountIndex.hpp>

#include <psibase/AccountNumber.hpp>
#include <psibase/Table.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/Transact.hpp>

static constexpr bool        enable_print               = false;
static constexpr std::size_t MIN_ALLOWED_ACCOUNT_LENGTH = 8;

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
      // A preapproval with no spelling cannot establish that a hashed
      // primary is outside the reserved namespace.
      else if (name.isHashed() || name.str().starts_with("x-"))
      {
         check(getSender() == getReceiver(),
               "The 'x-' account prefix is reserved for infrastructure providers");
      }
      else
      {
         // The service itself and nobody else: no account has this by its
         // name (gofractally/psibase#3441).
         check(getSender() == getReceiver(), "unauthorized");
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
            check(strName.length() >= MIN_ALLOWED_ACCOUNT_LENGTH,
                  "account name must be at least " + std::to_string(MIN_ALLOWED_ACCOUNT_LENGTH) +
                      " characters: " + strName);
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

   namespace
   {
      // Says that the account's `authSequence` moved (AuthSeqMoved): at
      // every write that moves it, and nowhere else.
      void authSeqMoved(AccountNumber account)
      {
         std::vector<AccountNumber> told{account};
         auto                       data = psio::to_pssz(AuthSeqMoved{.account = account});
         emitUiEvent(AuthSeqMoved::eventBit, told, data);
      }
   }  // namespace

   void Accounts::assignAuth(AccountNumber name, AccountNumber authService)
   {
      auto accountTable = open<AccountTable>();
      auto account      = accountTable.getIndex<0>().get(name);
      check(account.has_value(), "account " + name.str() + " does not exist");

      to<AuthInterface>(authService).canAuthUserSys(name);

      account->authService = authService;
      ++account->authSequence;
      accountTable.put(*account);
      authSeqMoved(name);
   }

   // A FROZEN ACCOUNT KEEPS `auth-none` UNTIL IT IS UNFROZEN. It sends no
   // transaction of its own, but this action is reached as it by its own
   // code, which still runs when it is called, and by two accounts that
   // Transact lets run any action as it: the primary of a numbered
   // sub-account and its auth service's own (`auth-none`). Each would put
   // an auth service back while the frozen table still names it. Asked
   // here and not in assignAuth, which unfreeze goes through.
   void Accounts::setAuthServ(psibase::AccountNumber authService)
   {
      auto sender = getSender();
      if (open<FrozenTable>(KvMode::read).get(sender))
         abortMessage("account " + sender.str() + " is frozen: its auth service cannot be set");
      assignAuth(sender, authService);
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
         authSeqMoved(name);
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
