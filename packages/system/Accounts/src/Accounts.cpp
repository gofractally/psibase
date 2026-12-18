#include <services/system/Accounts.hpp>
#include <services/system/AccountsUi.hpp>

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
      if constexpr (enable_print)
         writeConsole("initial accounts: ");
      for (auto code : codeTable.getIndex<0>())
      {
         if constexpr (enable_print)
         {
            writeConsole(code.codeNum.str());
            writeConsole(" ");
         }
         accountTable.put({
             .accountNum  = code.codeNum,
             .authService = AuthDelegate::service,
         });
         ++totalAccounts;
      }

      statusTable.put({.totalAccounts = totalAccounts});
   }

   namespace
   {
      std::vector<psibase::AccountNumber> preapprovedAccounts = {};

      // WHO IS TOLD THAT A SLOT OF `account` CHANGED: the account.
      //
      // TO DO (gofractally/psibase#2593), HERE AND NOWHERE ELSE: the
      // persons behind the slots before and after the change (the owner
      // auth-delg's row names; the members auth-multi's row names) are not
      // told. This service cannot learn them the way that was proposed: a
      // service is refused the rows of another service (`db::open`, "cannot
      // read from another service's prefix"), and a call into the auth
      // service is what a slot change must never depend on. When there is
      // a way (the auth service's row made readable here, or the names
      // kept in a row of this service), they are added in this function,
      // each from a read by key, and nothing else changes.
      std::vector<AccountNumber> toldOfSlots(AccountNumber account)
      {
         return eachOnce({account});
      }
   }  // namespace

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
      else if (name.str().starts_with("x-"))
      {
         check(getSender() == getReceiver(),
               "The 'x-' account prefix is reserved for infrastructure providers");
      }
      else
      {
         check(getSender() == getReceiver() || getSender() == AccountNumber("namemarket"),
               "unauthorized");
      }

      preapprovedAccounts.push_back(name);
   }

   bool Accounts::newAccount(AccountNumber name, AccountNumber authService, NewAccountMode mode)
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

      std::string strName = name.str();
      if (enable_print)
      {
         writeConsole("new acc: ");
         writeConsole(strName);
         writeConsole("auth srv: ");
         writeConsole(authService.str());
      }

      check(name.value, "invalid account name");
      check(strName.back() != '-', "account name must not end in a hyphen");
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

      // Check compression roundtrip
      check(AccountNumber{strName}.value, "invalid account name");

      if (auto existing = accountIndex.get(name))
      {
         if (mode == NewAccountMode::requireNew ||
             mode == NewAccountMode::matchExisting && existing->authService != authService)
            abortMessage("account already exists");
         return false;
      }
      check(accountIndex.get(authService) != std::nullopt, "unknown auth service");

      Account account{
          .accountNum   = name,
          .authService  = authService,
          .authSequence = 0,
          .txSequence   = 0,
      };
      accountTable.put(account);

      ++status->totalAccounts;
      statusTable.put(*status);
      // To the account and to whoever sent this (once, if they are one)
      emitUi(AccountsUi::Created{.account = name, .manager = authService},
             eachOnce({name, getSender()}));
      return true;
   }

   void Accounts::assignAuth(AccountNumber name, AccountNumber authService)
   {
      auto accountTable = open<AccountTable>();
      auto account      = accountTable.getIndex<0>().get(name);
      check(account.has_value(), "account " + name.str() + " does not exist");

      to<AuthInterface>(authService).canAuthUserSys(name);

      // (the manager it has already: counted, nobody told)
      bool same            = account->authService == authService;
      account->authService = authService;
      ++account->authSequence;
      accountTable.put(*account);
      if (!same)
         emitUi(AccountsUi::ManagerSet{.account = name, .manager = authService},
                toldOfSlots(name));
   }

   void Accounts::setManager(psibase::AccountNumber authService)
   {
      assignAuth(getSender(), authService);
   }

   void Accounts::setOwner(psibase::AccountNumber authService)
   {
      auto name         = getSender();
      auto accountTable = open<AccountTable>();
      auto account      = accountTable.getIndex<0>().get(name);
      check(account.has_value(), "account " + name.str() + " does not exist");

      to<AuthInterface>(authService).canAuthUserSys(name);

      // (read for the event: the owner it has already is told to nobody)
      auto owners = open<OwnerTable>();
      auto before = owners.get(name);
      owners.put(AccountOwner{.account = name, .authService = authService});
      ++account->authSequence;
      accountTable.put(*account);
      if (!before || before->authService != authService)
         emitUi(AccountsUi::OwnerSet{.account = name, .owner = authService}, toldOfSlots(name));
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

   psibase::AccountNumber Accounts::getOwnerOf(psibase::AccountNumber account)
   {
      auto manager = getAuthOf(account);
      auto owner   = Tables{getReceiver(), KvMode::read}.open<OwnerTable>().get(account);
      return owner ? owner->authService : manager;
   }

   std::optional<psibase::AccountNumber> Accounts::getOwnerRow(psibase::AccountNumber account)
   {
      auto owner = Tables{getReceiver(), KvMode::read}.open<OwnerTable>().get(account);
      if (owner)
         return owner->authService;
      return {};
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
      if (!accountRow)
         return;
      bool isSlot = accountRow->authService == getSender();
      if (!isSlot)
      {
         auto owner = open<OwnerTable>().get(name);
         isSlot     = owner && owner->authService == getSender();
      }
      if (isSlot)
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
      auto owners = open<OwnerTable>();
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
            auto owner = owners.get(account);
            frozen.put(FrozenAccount{.account      = account,
                                     .authService  = previous,
                                     .ownerService = owner ? owner->authService : nullAccount});
            if (owner)
            {
               owners.remove(*owner);
               emitUi(AccountsUi::OwnerSet{.account = account, .owner = std::nullopt},
                      toldOfSlots(account));
            }
            assignAuth(account, authNoneService);
            emit().history().froze(account, memo);
         }
      }
   }

   void Accounts::unfreeze(std::vector<AccountNumber> accounts, std::optional<std::string> memo)
   {
      check(getSender() == service, "unauthorized");
      auto frozen = open<FrozenTable>();
      auto owners = open<OwnerTable>();
      for (auto account : accounts)
      {
         if (auto saved = frozen.get(account))
         {
            assignAuth(account, saved->authService);
            if (saved->ownerService != nullAccount)
            {
               owners.put(AccountOwner{.account = account, .authService = saved->ownerService});
               emitUi(AccountsUi::OwnerSet{.account = account, .owner = saved->ownerService},
                      toldOfSlots(account));
            }
            frozen.remove(*saved);
            emit().history().unfroze(account, memo);
         }
      }
   }

}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::Accounts)
