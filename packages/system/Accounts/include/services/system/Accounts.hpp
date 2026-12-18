#pragma once
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/name.hpp>
#include <psibase/nativeTables.hpp>
#include <chrono>

#include <optional>
#include <string>
#include <vector>

namespace SystemService
{
   /// Shows statistics accross accounts
   ///
   /// `totalAccounts` holds the total number of accounts on chain
   struct AccountsStatus
   {
      uint32_t totalAccounts = 0;
   };
   PSIO_REFLECT(AccountsStatus, totalAccounts)
   using AccountsStatusTable = psibase::Table<AccountsStatus, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(AccountsStatusTable)

   /// Structure of an account
   ///
   /// `accountNum` is the name of the account
   /// `authService` is the account's MANAGER: the auth service asked first
   /// when `accountNum` is the sender of a routine action. It is also the
   /// account's owner unless the account has a row in the [OwnerTable].
   struct Account
   {
      psibase::AccountNumber accountNum;
      psibase::AccountNumber authService;
      /// authSequence is used to prevent authorization for actions
      /// from carrying over when an account's authorization is changed.
      /// Services such as staged-tx that remember approvals should
      /// also record the current authSequence when the approval was
      /// given and invalidate the approval if the authSequence
      /// has changed. The sequence is 64 bits, to make cycling it
      /// infeasible.
      std::uint64_t authSequence;
      /// The sequence number of the last sequenced transaction applied
      /// with this account as the sender of its first action
      /// (gofractally/psibase#2512): the next one must carry a greater
      /// number. 0: none yet. It is not `authSequence` and nothing but
      /// [Accounts::useTxSeq] changes it. The row has this field from the
      /// account's creation, so storing a sequence rewrites the row at the
      /// size it has.
      std::uint32_t txSequence = 0;
   };
   PSIO_REFLECT(Account, accountNum, authService, authSequence, txSequence)
   using AccountTable = psibase::Table<Account, &Account::accountNum>;
   PSIO_REFLECT_TYPENAME(AccountTable)

   /// The OWNER of an account, where one is set
   /// (gofractally/psibase#2593): the auth service that is the only one
   /// asked for the account's owner-level actions, and that is asked for
   /// any other action its manager refuses. An account with no row here
   /// has one authority: its manager ([Account::authService]) is its owner.
   ///
   /// A slot names an auth service and nothing else; each auth service
   /// keeps its own state. The row is apart from the account's row, which
   /// every sequenced transaction rewrites.
   struct AccountOwner
   {
      psibase::AccountNumber account;
      psibase::AccountNumber authService;
   };
   PSIO_REFLECT(AccountOwner, account, authService)
   using OwnerTable = psibase::Table<AccountOwner, &AccountOwner::account>;
   PSIO_REFLECT_TYPENAME(OwnerTable)

   /// The owner of an account that is currently frozen, to restore on
   /// unfreeze: a row only for an account that had an owner row when it was
   /// frozen. A frozen account has no owner row: its one authority is
   /// `auth-none`.
   struct FrozenOwner
   {
      psibase::AccountNumber account;
      psibase::AccountNumber authService;
   };
   PSIO_REFLECT(FrozenOwner, account, authService)
   using FrozenOwnerTable = psibase::Table<FrozenOwner, &FrozenOwner::account>;
   PSIO_REFLECT_TYPENAME(FrozenOwnerTable)

   /// What a sequenced transaction is refused with when its sequence is not
   /// above its account's last (gofractally/psibase#2512)
   inline std::string txSequenceUsed(psibase::AccountNumber account,
                                     std::uint64_t          sequence,
                                     std::uint32_t          last)
   {
      return "transaction sequence " + std::to_string(sequence) + " is not above the last of " +
             account.str() + ", " + std::to_string(last) +
             ": this or a later transaction of the account was applied";
   }

   /// An account that is currently frozen.
   /// `authService` is the manager to restore on unfreeze.
   struct FrozenAccount
   {
      psibase::AccountNumber account;
      psibase::AccountNumber authService;
   };
   PSIO_REFLECT(FrozenAccount, account, authService)
   using FrozenTable = psibase::Table<FrozenAccount, &FrozenAccount::account>;
   PSIO_REFLECT_TYPENAME(FrozenTable)

   /// Determines the behavior of `newAccount` when the
   /// requested account already exists
   enum class NewAccountMode : std::uint8_t
   {
      /// An existing account will be unchanged.
      keepExisting,
      /// If the account already exists, it must match
      /// the parameters that are passed to `newAccount`.
      /// This should be used when idempotent account
      /// creation is needed.
      matchExisting,
      /// The account must not already exist.
      requireNew,
   };

   PSIO_REFLECT_ENUM(NewAccountMode, keepExisting, matchExisting, requireNew)

   /// A `NewAccountMode` is one of its three enumerators: any other value
   /// is refused wherever one is read or written.
   inline psio::codec_status newAccountModeInRange(const NewAccountMode& mode) noexcept
   {
      if (static_cast<std::uint8_t>(mode) <= static_cast<std::uint8_t>(NewAccountMode::requireNew))
         return psio::codec_ok();
      return psio::codec_fail("mode out of range", 0, "NewAccountMode");
   }
}  // namespace SystemService

PSIO_INVARIANT(SystemService::NewAccountMode, SystemService::newAccountModeInRange)

namespace SystemService
{
   /// This service facilitates the creation of new accounts
   ///
   /// Only the Accounts service itself and the `inviteService` may create new accounts.
   /// Other services may also use this service to check if an account exists.
   // TODO: account deletion, with an index to prevent reusing IDs
   class Accounts : public psibase::Service
   {
     public:
      /// "accounts"
      static constexpr auto service = psibase::AccountNumber("accounts");
      /// "invite"
      static constexpr auto inviteService = psibase::AccountNumber("invite");
      /// "auth-none"
      static constexpr auto authNoneService = psibase::AccountNumber("auth-none");
      /// AccountNumber 0 is reserved for the null account
      static constexpr psibase::AccountNumber nullAccount = psibase::AccountNumber(0);

      using Tables =
          psibase::ServiceTables<AccountsStatusTable,
                                 AccountTable,
                                 FrozenTable,
                                 OwnerTable,
                                 FrozenOwnerTable>;

      /// Only called once during chain initialization
      ///
      /// Creates accounts for other system services.
      void init();

      /// Preapprove an account of any length to be created within this transaction.
      /// If an account is preapproved, it will bypass naming restrictions.
      ///
      /// The `Accounts` or `NameMarket` service must authorize this action.
      /// Names with an "x-" prefix must be preapproved by the `Accounts` service specifically.
      ///
      /// The preapproval only lasts for the duration of the transaction context, after
      /// which the preapproval is cleared.
      void preapproveAcc(psibase::AccountNumber name);

      /// Used to create a new account with a specified auth service
      ///
      /// The behavior if the account already exists is determined by `mode`
      ///
      /// Returns true if an account was created
      bool newAccount(psibase::AccountNumber name,
                      psibase::AccountNumber authService,
                      NewAccountMode         mode);

      /// Sets the sender's MANAGER: the auth service asked first for the
      /// sender's routine actions ([Account::authService]).
      ///
      /// An owner-level action: as a top-level action, or through
      /// [Transact::runAs], [Transact] asks the account's owner only (the
      /// manager, for an account with no owner set). The action itself
      /// aborts unless it runs under the owner's authority
      /// ([Transact::authorizedAsOwner]): a call the account's own code
      /// makes does not.
      ///
      /// `authService` must accept the account (`canAuthUserSys`); the
      /// action aborts if it does not. Adds one to the account's
      /// `authSequence`, so approvals remembered under the previous
      /// authority end.
      void setManager(psibase::AccountNumber authService);

      /// Sets the sender's OWNER: the auth service that alone is asked for
      /// the sender's owner-level actions, and that is asked for any other
      /// action the manager refuses ([OwnerTable]). An account uses it to
      /// put its own owner slot on an auth service.
      ///
      /// An owner-level action, as [setManager] is: the owner in place
      /// decides who the next owner is.
      ///
      /// `authService` must accept the account (`canAuthUserSys`); the
      /// action aborts if it does not. Writes the account's owner row
      /// (also when `authService` is the manager: the service is then
      /// asked in both roles) and adds one to the account's
      /// `authSequence`.
      void setOwner(psibase::AccountNumber authService);

      /// Returns data about an account from the accounts table
      std::optional<Account> getAccount(psibase::AccountNumber name);

      /// Returns the manager of the specified account (its
      /// [Account::authService])
      ///
      /// Aborts if the account does not exist
      psibase::AccountNumber getAuthOf(psibase::AccountNumber account);

      /// Returns the owner of the specified account: the auth service of
      /// its owner row, or its manager if it has none
      ///
      /// Aborts if the account does not exist
      psibase::AccountNumber getOwnerOf(psibase::AccountNumber account);

      /// Returns the owner the specified account set: the auth service of
      /// its owner row; none if it has no owner row (its manager is then
      /// its owner). One read. Does not look at whether the account exists.
      std::optional<psibase::AccountNumber> getOwnerRow(psibase::AccountNumber account);

      /// Records `sequence` as the last sequence of `account` and returns
      /// the account's auth service: what [Transact] calls, in place of
      /// `getAuthOf`, for the sender of the first action of a sequenced
      /// transaction (gofractally/psibase#2512). One read and one write, at
      /// the same size, of the row `getAuthOf` reads.
      ///
      /// Aborts if the account does not exist, or if `sequence` is not
      /// greater than the account's last: the transaction, or a later one
      /// of the account, was applied. How far ahead a sequence may be is
      /// Transact's rule, not checked here.
      ///
      /// Only the Transact service may call this.
      psibase::AccountNumber useTxSeq(psibase::AccountNumber account, std::uint32_t sequence);

      /// Return value indicates whether the account `name` exists
      bool exists(psibase::AccountNumber name);

      /// An auth service should call this whenever an account's
      /// auth rules change. Has no effect if the sender is neither
      /// the account's manager nor its owner.
      void incAuthSeq(psibase::AccountNumber name);

      /// Freeze each account. Records its manager and its owner, switches the
      /// manager to `auth-none` and removes the owner row.
      /// Sender must be the accounts service.
      void freeze(std::vector<psibase::AccountNumber> accounts, std::optional<std::string> memo);

      /// Unfreeze each account. Restores the manager and the owner recorded by `freeze`.
      /// Sender must be the accounts service.
      void unfreeze(std::vector<psibase::AccountNumber> accounts, std::optional<std::string> memo);

      struct Events
      {
         struct History
         {
            void froze(psibase::AccountNumber account, std::optional<std::string> memo) {}
            void unfroze(psibase::AccountNumber account, std::optional<std::string> memo) {}
         };
      };

     private:
      void assignAuth(psibase::AccountNumber name, psibase::AccountNumber authService);
   };

   PSIO_REFLECT(Accounts,
                method(init),
                method(preapproveAcc, name),
                method(newAccount, name, authService, mode),
                method(setManager, authService),
                method(setOwner, authService),
                method(getAccount, name),
                method(getAuthOf, account),
                method(getOwnerOf, account),
                method(getOwnerRow, account),
                method(useTxSeq, account, sequence),
                method(exists, name),
                method(incAuthSeq, name),
                method(freeze, accounts, attr(memo, utf8)),
                method(unfreeze, accounts, attr(memo, utf8)),
                //
   )

   PSIBASE_REFLECT_TABLES(Accounts, Accounts::Tables)
   PSIBASE_REFLECT_HISTORY_EVENTS(Accounts,  //
                                  method(froze, account, attr(memo, utf8)),
                                  method(unfroze, account, attr(memo, utf8)))
}  // namespace SystemService
