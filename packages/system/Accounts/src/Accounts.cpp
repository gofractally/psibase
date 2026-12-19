#include <services/system/Accounts.hpp>

#include <psibase/AccountNumber.hpp>
#include <psibase/Table.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/api.hpp>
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

   namespace
   {
      // Who may offer the ownership of `account`, and take an offer back:
      // its holder, or the account itself while it has no owner.
      AccountNumber ownerOrSelf(AccountNumber account)
      {
         auto row =
             Accounts::Tables{Accounts::service, KvMode::read}.open<OwnershipTable>().get(account);
         return row ? row->holder : account;
      }

      template <typename Event>
      void tell(const Event& event, std::initializer_list<AccountNumber> audience)
      {
         std::vector<AccountNumber> readers;
         for (auto account : audience)
            if (!std::ranges::contains(readers, account))
               readers.push_back(account);
         emitUiEvent(Event::eventBit, readers, psio::to_pssz(event));
      }
   }  // namespace

   void Accounts::offerOwner(AccountNumber account, AccountNumber to)
   {
      check(exists(account), "account " + account.str() + " does not exist");
      auto holder = ownerOrSelf(account);
      if (getSender() != holder)
         abortMessage("only the owner of " + account.str() + " changes its owner");
      check(exists(to), "account " + to.str() + " does not exist");
      check(to != holder, to.str() + " is the owner of " + account.str() + " already");
      open<OwnerOfferTable>().put(OwnerOffer{
          .account       = account,
          .to            = to,
          .giver         = holder,
          .giverSequence = open<AccountTable>(KvMode::read).getIndex<0>().get(holder)->authSequence,
      });
      tell(OwnerOffered{.account = account, .holder = holder, .to = to}, {account, holder, to});
   }

   void Accounts::acceptOwner(AccountNumber account)
   {
      auto offers = open<OwnerOfferTable>();
      auto offer  = offers.get(account);
      if (!offer || offer->to != getSender())
         abortMessage("the ownership of " + account.str() + " is not on offer to " +
                      getSender().str());
      auto owners   = open<OwnershipTable>();
      auto previous = ownerOrSelf(account);
      // An ownership does not move while the account, or whoever gave the
      // offer, is frozen: nobody could take the offer back, and the
      // account's manager would come back under an owner that was not
      // there.
      for (auto name : {account, offer->giver})
         check(!open<FrozenTable>(KvMode::read).get(name).has_value(),
               "account " + name.str() + " is frozen");
      // The offer is its giver's of the day it was made.
      {
         auto giver = open<AccountTable>(KvMode::read).getIndex<0>().get(offer->giver);
         if (offer->giver != previous || !giver || giver->authSequence != offer->giverSequence)
            abortMessage("the offer of the ownership of " + account.str() +
                         " is void: the authorization of " + offer->giver.str() +
                         " changed after it was made");
      }
      if (offer->to == account)
      {
         // Given back to the account: it has no owner
         if (auto row = owners.get(account))
            owners.remove(*row);
      }
      else
         owners.put(Ownership{.account = account, .holder = offer->to});
      offers.remove(*offer);
      tell(OwnerSet{.account = account, .previous = previous, .holder = offer->to},
           {account, previous, offer->to});
   }

   void Accounts::declineOwner(AccountNumber account)
   {
      auto offers = open<OwnerOfferTable>();
      auto offer  = offers.get(account);
      if (!offer || offer->to != getSender())
         abortMessage("the ownership of " + account.str() + " is not on offer to " +
                      getSender().str());
      offers.remove(*offer);
   }

   void Accounts::withdrawOffer(AccountNumber account)
   {
      if (getSender() != ownerOrSelf(account))
         abortMessage("only the owner of " + account.str() + " changes its owner");
      auto offers = open<OwnerOfferTable>();
      auto offer  = offers.get(account);
      check(offer.has_value(), "the ownership of " + account.str() + " is not on offer");
      offers.remove(*offer);
   }

   void Accounts::setManagerOf(AccountNumber account, AccountNumber authService)
   {
      auto row = open<OwnershipTable>(KvMode::read).get(account);
      if (!row || row->holder != getSender())
         abortMessage("only the owner of " + account.str() + " replaces its manager");
      check(!open<FrozenTable>(KvMode::read).get(account).has_value(),
            "account " + account.str() + " is frozen");
      assignAuth(account, authService);
   }

   std::optional<AccountNumber> Accounts::getOwner(AccountNumber account)
   {
      auto row = open<OwnershipTable>(KvMode::read).get(account);
      if (row)
         return row->holder;
      return {};
   }

   std::optional<AccountNumber> Accounts::getOwnerOffer(AccountNumber account)
   {
      auto row = open<OwnerOfferTable>(KvMode::read).get(account);
      if (row)
         return row->to;
      return {};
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
