// TODO(cpp-catch-up): this C++ form lacks what the Rust form
// (../service-rs/src/lib.rs) has:
// - the hold as a bit of the account's row (`Account::held` in `state`):
//   `freeze` and `unfreeze` set and clear it, leave `authService` and
//   `authSequence` as they are, and keep no FrozenTable;
// - the action `decider(account)`: `accounts` while the account is held,
//   else its auth service; `useTxSeq` answers the same;
// - the auth interface (`checkAuthSys`, `canAuthUserSys`, `getDlgsSys`,
//   `isAuthSys`, `isRejectSys`), by which `accounts` says no for a held
//   account;
// - the refusal of `accounts` as an account's auth service;
// - the refusal, at `setAuthServ`, of an auth service that has no row
//   (`unknown auth service`), which `newAccount` refuses here too: code
//   can run as an account that has no row, and no account takes such a
//   one as its auth service;
// - a sub-account's own name (gofractally/psibase#3612): the actions
//   `setSubName` and `getSub`, the index of labels (table 4), a
//   sub-account's `fullName` as its own label and 0 at first (this form
//   writes the primary's name there, `fullName` below), and no
//   sub-account without its primary's row, at `newAccount` and at `init`;
// - the checked addition to `authSequence` (gofractally/psibase#3612): the
//   Rust form refuses a move of a number that is at its end (`auth
//   sequence exhausted`), where `++` here wraps it to 0. One addition is
//   not refused there: where a primary takes back the bit by which a
//   sub-account acts as it (the two items below), the bit of a
//   sub-account whose number is at its end is cleared and the number is
//   left, and the sub-account is not told: a primary is never locked by
//   a sub-account's row;
// - the action `codeChanged(account)`, by which `setcode` says that the
//   code an account runs changed: the account's `authSequence` moves by
//   one and bit 1 of `state` (the sub-account acts as its primary) is
//   cleared, as `setAuthServ` clears it; an account with no row is left;
// - the action `setActAs(child, enabled, expectedAuth, expectedSeq)`
//   (gofractally/psibase#3612), by which a primary account lets one of
//   its sub-accounts act as it, or no more: it sets and clears bit 1 of
//   `state`, with the number. It SETS it for the account whose auth
//   service and `authSequence` the primary names (`stale subaccount
//   authority` for another), and asks the sub-account's auth service
//   (`canActAsSys`). To CLEAR it the two that are named are not compared
//   with the row: the bit is taken back from whatever account the
//   sub-account is now, since its auth service moves its number when it
//   likes. Nothing sets the bit here;
// - the end of that bit with the primary that gave it
//   (gofractally/psibase#3612): wherever a PRIMARY account's own
//   `authSequence` moves (`setAuthServ`, `incAuthSeq`, `signOut`,
//   `codeChanged`), the Rust form clears bit 1 of every sub-account of
//   that primary that has it, in the same action, and moves each such
//   sub-account's number by one, telling it (`end_acting_as`: one pass
//   over the rows of the primary's sub-accounts, 255 at most);
// - an account's owner: table 2 (`OwnerTable`: account, `ownerSequence`,
//   the owner, which is a key as a claim; the number the FrozenTable has
//   here, which goes with the hold above), the actions `newOwned`,
//   `claimOwner`, `ownerOf` and `ownerAuth`, the history event
//   `ownerChanged` and the UI event `OwnerChanged` (bit 4). An owner's
//   key must name the code a verifier allowed for its type holds when the
//   owner is set, and the service holds that code (`SetCode::holdCode`);
//   `claimOwner` is refused while the sender is held. A sub-account
//   takes no owner, by either action.
// - a change of owner: the actions `changeOwner`, `acceptOwner`,
//   `cancelRequest` and `settle`, and the reads `recoveryOf` and
//   `requestsOf`. The owner's row keeps the count of the requests ever
//   made for the account and the one that is pending (`requests`,
//   `pending`: one at most). A request is due seven days on, is settled
//   only from that time and only once the key it names has signed for
//   it, and `settle` writes the owner and `ownerSequence` and nothing
//   else of the account. A hold stops a request's clock (`heldAt`:
//   `freeze` marks it, `unfreeze` moves `due` out by the hold's length).
//   Each step is told: the history events `requestMade`,
//   `requestAccepted` and `requestEnded`, the UI events of bits 5 to 7,
//   and `ownerChanged` with cause 2. `changeOwner` and `cancelRequest`
//   are taken only as the action of the sender's own owner's entry, and
//   `acceptOwner` only as an action of a transaction itself or the
//   action of an owner's entry: by what `Transact::callFrame` answers,
//   asked in the service's outermost running action alone (the Rust
//   library's `psibase_service::call_frame`; a form that lets itself be
//   entered again must answer a deeper call with neither). A request's
//   times are a block's own (32 bits of seconds), and `due` and the count
//   of requests are never wrapped: the action that would take either past
//   its end is refused. A hold marks a request that has no mark, and a
//   release moves the due time of one that has; `changeOwner` refuses a
//   held account and a frozen one itself, where no authority is asked
//   too (a chain's boot).
// - the owner's freeze: the action `ownerFreeze`, taken only as the action
//   of the sender's own owner's entry, sets bit 2 of `state` and ends each
//   pending request (`requestEnded` with `how` 1); the history event
//   `ownerFroze` and the UI event `OwnerFroze` (bit 8). It is refused
//   while the account runs code (its code row names code). `decider`
//   answers `accounts` for a frozen account as for a held one,
//   `checkAuthSys` and `ownerAuth` refuse it (a held account first), and
//   `recoveryOf` answers `frozen` from the bit. `unfreeze` clears bit 0
//   and no other bit. No action clears bit 2. `codeChanged` refuses an
//   account whose row has bit 2: `setcode` then undoes the change of
//   code, so a consent to code given ahead of the freeze in its
//   transaction gives no code after it. A release refuses a mark that is
//   after its block's time.
// - the freeze reaches the account's sub-accounts: one function answers
//   whether an account is frozen by its owner, by bit 2 of its own row
//   or, for a sub-account, of its primary account's row. `decider`,
//   `useTxSeq`, `checkAuthSys`, `ownerAuth`, `changeOwner`, `recoveryOf`
//   and `codeChanged` read it.
//   `codeChanged` refuses ahead of its return for an account that has no
//   row: code is set for a sub-account that was never made. `ownerFreeze`
//   is refused while one of the account's sub-accounts, `+1` to `+255`,
//   runs code, row or no row: one pass over the native code table, whose
//   keys are in the order of the account's number. The hold (bit 0) does
//   not reach a sub-account.
//   doc/consensus/vectors/owner-change.json is the least this form is held
//   to for the three items above: its cases, step by step, with the
//   owner's row as bytes.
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
      // TODO(cpp-catch-up): `accounts` itself is refused as the auth service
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

      // TODO(cpp-catch-up): `accounts` itself is refused as the auth service,
      // and so is an account that has no row (`unknown auth service`)
      to<AuthInterface>(authService).canAuthUserSys(name);

      account->authService = authService;
      ++account->authSequence;
      accountTable.put(*account);
      authSeqMoved(name);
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

   // TODO(cpp-catch-up): the action `decider`, and the auth interface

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
      // TODO(cpp-catch-up): answers the decider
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

   // SIGNING OUT EVERYWHERE: the sender's own number, by one. A sign-in's
   // token is held to the number, so every sign-in of the account made
   // before this ends. No argument: nobody moves another account's number
   // by it.
   void Accounts::signOut()
   {
      auto name         = getSender();
      auto accountTable = open<AccountTable>();
      auto accountRow   = accountTable.getIndex<0>().get(name);
      check(accountRow.has_value(), "account " + name.str() + " does not exist");
      ++accountRow->authSequence;
      accountTable.put(*accountRow);
      authSeqMoved(name);
   }

   bool Accounts::exists(AccountNumber name)
   {
      return getAccount(name) != std::nullopt;
   }

   // TODO(cpp-catch-up): sets `Account::held` and nothing else of the row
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

   // TODO(cpp-catch-up): clears `Account::held` and nothing else of the row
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
